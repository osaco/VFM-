//! Native mouse-wheel capture and cursor visibility for the Slint window.
//!
//! # Why this module exists
//!
//! Slint 1.19's `TouchArea` never receives wheel events, and the bundled winit
//! backend does not expose `MouseScrollDelta` to Slint's item tree, so the
//! settings row for "Mouse wheel: volume / seek" was disabled with a visible
//! reason instead of pretending to work (see `main_window.slint`). The window is
//! therefore subclassed exactly like `dnd.rs` does, and `WM_MOUSEWHEEL` is
//! consumed here and forwarded to a Rust closure on the UI thread.
//!
//! # Why the subclass chain is safe
//!
//! The hook is a comctl32 subclass (`SetWindowSubclass` /
//! `RemoveWindowSubclass` / `DefSubclassProc`). comctl32 keeps its own
//! per-window dispatch table, so installing and removing never touch
//! `GWLP_WNDPROC`: AccessKit installs a raw `SetWindowLongPtrW` procedure on
//! top and removes it by restoring that slot
//! (`accesskit_windows-0.35.2/src/subclass.rs`), and neither side can
//! invalidate the other — there is no saved procedure of ours to restore.
//! Messages this hook does not consume are forwarded with `DefSubclassProc`,
//! so Slint's frameless-window, DPI and input handling keep working.
//! `GWLP_USERDATA` is never touched: it belongs to winit.
//!
//! # Why `unsafe` lives here
//!
//! `crates/app` denies `unsafe_op_in_unsafe_fn` and undocumented unsafe blocks,
//! but does not forbid `unsafe_code` (the workspace table never sets it). Raw FFI
//! is confined to this module, every block carries a `SAFETY:` comment, and the
//! window procedure is panic-hardened so an unwind can never cross the
//! `extern "system"` boundary.

use std::cell::RefCell;
use std::ffi::{c_int, c_void};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// `WM_MOUSEWHEEL` — vertical wheel, `HIWORD(wparam)` is the signed delta.
const WM_MOUSEWHEEL: u32 = 0x020A;
/// `WHEEL_DELTA` — one notch is 120.
const WHEEL_DELTA: i16 = 120;
/// `WM_APPCOMMAND` — media keys and the Windows volume/media overlay.
const WM_APPCOMMAND: u32 = 0x0319;
/// `WM_CLOSE` — the first message of the close sequence. The subclass removes
/// itself here, while the window is still alive and before Slint hides it,
/// so teardown never has to restore a window procedure at all.
const WM_CLOSE: u32 = 0x0010;

/// The media keys this player acts on.
///
/// Only actions the application can already perform are listed. Next/previous
/// are deliberately absent: advancing the queue lives in the UI callback, and
/// swallowing those keys to do nothing would be worse than letting the system
/// handle them, so their codes are forwarded instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    Stop,
}

/// Decode the `APPCOMMAND_*` code carried in `HIWORD(lparam)` of
/// `WM_APPCOMMAND`.
///
/// Returns `None` for every other command so the window procedure can pass it
/// to the system: swallowing, say, a browser-back button would be rude.
pub fn media_key_from_appcommand(code: usize) -> Option<MediaKey> {
    Some(match code {
        13 => MediaKey::Stop,
        14 => MediaKey::PlayPause,
        _ => return None,
    })
}

type Hwnd = *mut c_void;

/// `SUBCLASSPROC` — the callback signature comctl32 invokes for a subclass.
type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

/// `SetWindowSubclass` identifier for this module's hook. Unique within the
/// window; the value spells "VFMW" for debuggers.
const WHEEL_SUBCLASS_ID: usize = 0x5646_4D57;

/// Receives `notches`: positive is wheel up, negative is wheel down.
type WheelHandler = Box<dyn Fn(i32)>;
/// Receives a media key press.
type MediaHandler = Box<dyn Fn(MediaKey)>;

thread_local! {
    static ON_WHEEL: RefCell<Option<WheelHandler>> = const { RefCell::new(None) };
    static ON_MEDIA: RefCell<Option<MediaHandler>> = const { RefCell::new(None) };
}

/// Owns the comctl32 subclass for one window; dropping it removes the
/// subclass. It is safe to drop even after the window is hidden or another
/// subclasser has removed its own hook: removal never restores a window
/// procedure.
///
/// One subclass serves both the wheel and the media keys: comctl32 orders
/// multiple subclasses by install time, and a single owner keeps the
/// `SAFETY:` argument the same for both messages.
pub struct WheelHook {
    hwnd: Hwnd,
}

impl WheelHook {
    /// Subclass `hwnd` and route every vertical wheel notch to `on_wheel`.
    ///
    /// Returns `None` when the window procedure cannot be subclassed, leaving
    /// the window completely untouched (the caller then keeps the UI row
    /// disabled and says why).
    /// Subclass `hwnd` and route wheel notches to `on_wheel` and media keys
    /// (`WM_APPCOMMAND`) to `on_media`.
    pub fn install(
        hwnd: usize,
        on_wheel: impl Fn(i32) + 'static,
        on_media: impl Fn(MediaKey) + 'static,
    ) -> Option<Self> {
        if hwnd == 0 {
            return None;
        }
        ON_WHEEL.with(|slot| *slot.borrow_mut() = Some(Box::new(on_wheel)));
        ON_MEDIA.with(|slot| *slot.borrow_mut() = Some(Box::new(on_media)));
        let hwnd = hwnd as Hwnd;

        // SAFETY: `hwnd` is the live handle the caller supplied. comctl32 keeps
        // its own per-window dispatch table, so installing never touches
        // `GWLP_WNDPROC`: a raw subclasser installed later (AccessKit) can
        // change or remove its own procedure without invalidating anything we
        // would otherwise have to restore.
        let installed =
        // SAFETY: `hwnd` is a live comctl32 window handle at this point (checked by
        // the caller), the subclass id is unique to this module, and the instance
        // data is unused. SetWindowSubclass keeps its own per-window dispatch
        // table, so installing never touches GWLP_WNDPROC.
            unsafe { SetWindowSubclass(hwnd, wheel_subclass_proc, WHEEL_SUBCLASS_ID, 0) };
        if installed == 0 {
            ON_WHEEL.with(|slot| *slot.borrow_mut() = None);
            ON_MEDIA.with(|slot| *slot.borrow_mut() = None);
            return None;
        }
        Some(Self { hwnd })
    }
}

impl WheelHook {
    /// Explicitly removes the wheel subclass from the window-close path,
    /// before Slint hides the window. Idempotent: callers can still drop the
    /// guard afterwards, and a second call is a no-op.
    pub fn remove(&mut self) {
        // SAFETY: `hwnd` was valid when installed. A destroyed window must not
        // be touched; comctl32 removed the subclass with the window, so the
        // removal below would only report that it is already gone. Removing a
        // subclass that was already taken down by `WM_CLOSE` is likewise a
        // documented no-op (returns FALSE).
        unsafe {
            if IsWindow(self.hwnd) != 0 {
                RemoveWindowSubclass(self.hwnd, wheel_subclass_proc, WHEEL_SUBCLASS_ID);
            }
        }
        ON_WHEEL.with(|slot| *slot.borrow_mut() = None);
        ON_MEDIA.with(|slot| *slot.borrow_mut() = None);
    }
}

impl Drop for WheelHook {
    fn drop(&mut self) {
        self.remove();
    }
}

/// comctl32 subclass callback installed over the window's procedure chain.
///
/// `WM_MOUSEWHEEL` is consumed (returns 0) after handing the notch count to
/// the Rust callback; `WM_CLOSE` removes the subclass itself; every other
/// message is forwarded with `DefSubclassProc` so Slint keeps receiving its
/// own messages.
unsafe extern "system" fn wheel_subclass_proc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _subclass_id: usize,
    _ref_data: usize,
) -> isize {
    /// Forwards the current message to the next procedure in comctl32's
    /// chain, which ends at winit's own procedure.
    macro_rules! forward {
        () => {{
            // SAFETY: `DefSubclassProc` continues the documented comctl32
            // subclass chain for `hwnd`, which is live while this message is
            // being dispatched, and only reads the message values passed in.
            // Panics further down the chain are contained here: an unwind
            // must never cross an `extern "system"` boundary.
            match catch_unwind(AssertUnwindSafe(|| unsafe {
                DefSubclassProc(hwnd, msg, wparam, lparam)
            })) {
                Ok(result) => result,
                // Zero is the "not handled" result; the panic has already been
                // reported by its own hook, and the message loop must keep
                // running rather than inherit a poisoned return value.
                Err(_) => 0,
            }
        }};
    }

    if msg == WM_CLOSE {
        // Explicit teardown at the start of the close sequence, while the
        // window is alive and before Slint hides it — never a window-procedure
        // restore. Removing the subclass from inside its own callback is the
        // documented comctl32 pattern, and because subclass callbacks run in
        // reverse installation order, every subclasser that removes itself on
        // `WM_CLOSE` unwinds the chain in the reverse of install order.
        // SAFETY: `hwnd` is live and the (procedure, id) pair identifies
        // exactly the subclass this module installed.
        unsafe { RemoveWindowSubclass(hwnd, wheel_subclass_proc, WHEEL_SUBCLASS_ID) };
        return forward!();
    }

    if msg == WM_APPCOMMAND {
        // `HIWORD(lparam)` holds the `APPCOMMAND_*` code. A command this
        // player does not act on is forwarded, so the shell keeps handling it
        // (for example the volume overlay).
        let code = ((lparam >> 16) & 0x0FFF) as usize;
        let Some(key) = media_key_from_appcommand(code) else {
            return forward!();
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            ON_MEDIA.with(|slot| {
                if let Some(handler) = slot.borrow().as_ref() {
                    handler(key);
                }
            });
        }));
        if outcome.is_err() {
            eprintln!("vfm: media-key handler panicked; the key was ignored");
            return forward!();
        }
        // Consumed: the key was acted on, and letting it through would make the
        // shell open its own media player or double-toggle playback.
        return 1;
    }

    if msg != WM_MOUSEWHEEL {
        return forward!();
    }

    // `HIWORD(wparam)` is the signed rotation delta in multiples of
    // `WHEEL_DELTA`; `LOWORD` is the key state, which the player does not use.
    let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
    let notches = i32::from(delta / WHEEL_DELTA);

    // The Rust callback runs inside `catch_unwind`: an unwind must never cross
    // an `extern "system"` boundary.
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        ON_WHEEL.with(|slot| {
            if let Some(handler) = slot.borrow().as_ref() {
                if notches != 0 {
                    handler(notches);
                }
            }
        })
    }));
    if outcome.is_err() {
        // Contain the panic and report it; the wheel must keep working after a
        // failed step.
        eprintln!("vfm: mouse-wheel handler panicked; the notch was ignored");
    }

    // Consumed: nothing below understands the wheel, and letting it through
    // would scroll the settings page while the pointer is over the video.
    0
}

/// The Win32 `BOOL` argument for `ShowCursor`: 1 shows, **0** hides.
///
/// `-1` is *not* false — it is a non-zero `BOOL`, i.e. TRUE, which made the
/// cursor counter climb forever and froze the UI thread in fullscreen.
fn cursor_step(visible: bool) -> c_int {
    if visible {
        1
    } else {
        0
    }
}

/// Show or hide the pointer for this thread's windows.
///
/// `ShowCursor` keeps a per-thread display counter, so a single call is not
/// enough when the counter has drifted; it is stepped until it is on the
/// requested side, which is what every player does when the HUD auto-hides in
/// fullscreen.
pub fn set_cursor_visible(visible: bool) {
    // `ShowCursor` takes a Win32 `BOOL`: FALSE is exactly 0, TRUE is 1.
    // Passing -1 for "hide" is a classic trap: any non-zero value is TRUE, so
    // the counter goes up instead of down and the old unbounded loop froze the
    // UI thread on the first fullscreen HUD auto-hide.

    // SAFETY: `ShowCursor` takes no pointers and only mutates the calling
    // thread's cursor counter, so the loop cannot touch unrelated memory.
    unsafe {
        let step = cursor_step(visible);
        let mut count = ShowCursor(step);
        // Bounded: a counter the system refuses to move must never freeze the
        // UI thread. In practice one call is enough (0 -> -1 or -1 -> 0).
        let mut steps = 1;
        while ((visible && count < 0) || (!visible && count >= 0)) && steps < 16 {
            count = ShowCursor(step);
            steps += 1;
        }
        if (visible && count < 0) || (!visible && count >= 0) {
            eprintln!(
                "vfm: cursor display counter did not reach visible={visible} after {steps} calls (count={count}); leaving it as the system has it"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_step_uses_win32_bool_not_negative_one() {
        // Regression: -1 is TRUE to ShowCursor, so hiding with it incremented
        // the display counter forever and hung the UI thread.
        assert_eq!(cursor_step(true), 1);
        assert_eq!(cursor_step(false), 0);
        assert_ne!(cursor_step(false), -1);
    }

    #[test]
    fn media_keys_map_only_to_actions_the_player_has() {
        assert_eq!(media_key_from_appcommand(14), Some(MediaKey::PlayPause));
        assert_eq!(media_key_from_appcommand(13), Some(MediaKey::Stop));
    }

    #[test]
    fn other_appcommands_are_left_to_the_system() {
        // Next/previous track (11, 12), browser back (1), volume (10): the
        // player must not swallow a key it cannot act on.
        for code in [0, 1, 10, 11, 12, 15, 4095] {
            assert_eq!(media_key_from_appcommand(code), None, "code {code}");
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn IsWindow(hwnd: Hwnd) -> c_int;
    fn ShowCursor(show: c_int) -> c_int;
}

// comctl32 subclass management. `SetWindowSubclass`/`RemoveWindowSubclass`
// exist only in comctl32 6.x; the loader binds that version because
// `build.rs` embeds the `Microsoft.Windows.Common-Controls` dependency
// through `vfm.exe.manifest`.
#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(
        hwnd: Hwnd,
        proc_: SubclassProc,
        subclass_id: usize,
        ref_data: usize,
    ) -> i32;
    fn RemoveWindowSubclass(hwnd: Hwnd, proc_: SubclassProc, subclass_id: usize) -> i32;
    fn DefSubclassProc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
}
