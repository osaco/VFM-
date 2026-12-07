//! WP-01b graft: MAINE vlc-wrapper/src/video.rs verbatim (the GPU-consumable
//! vmem bridge: VideoFrames ring + FrameLease + format negotiation).
//! Coexists with video.rs (the FrameSwap CPU path, the default).
//! Aligned pixel buffers shared between libVLC and a UI consumer.
//!
//! # Ownership
//! FREE → WRITING → READY → READING → FREE; only the state owner touches
//! pixels. Two slots are used so the vout thread never blocks on the renderer.
//!
//! # Format negotiation
//! [`VideoFrames::new`] takes a *fallback* size only. The real decoded size is
//! negotiated per media by [`format_cb`], which libVLC calls on the vout thread
//! before the first frame. [`VideoFrames::format`] returns what was actually
//! agreed. See `install` for the fallback path.
//!
//! # libVLC invariants honoured here
//! Verified against vlc 3.0.x `modules/video_output/vmem.c`,
//! `src/misc/picture.c` and `include/vlc_fourcc.h`:
//! * `picture_Setup` asserts `i_pitch % 64 == 0`, so every negotiated pitch is
//!   rounded up to a multiple of [`PITCH_ALIGN`] (64).
//! * libVLC copies rows with `memcpy` and never assumes plane contiguity, so
//!   each plane may live in its own allocation.
//! * `vmem.c` treats a format callback returning `0` planes as "no pictures"
//!   and fails the vout, therefore the callback never returns 0: it falls back
//!   to a single RV32 plane instead.
//! * `vmem-lock` is handed a `void *planes[PICTURE_PLANE_MAX]` array; only the
//!   first `PICTURE_PLANE_MAX` (4) entries are ever filled.

use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

use crate::{sys, VlcError};

const FREE: u8 = 0;
const WRITING: u8 = 1;
const READY: u8 = 2;
const READING: u8 = 3;

/// `PICTURE_PLANE_MAX` in vlc 3.0.x. libVLC copies `PICTURE_PLANE_MAX` entries
/// out of the array returned by the lock/format callbacks, never more.
pub(crate) const MAX_PLANES: usize = 4;

/// `picture_Setup` asserts `i_pitch % 64 == 0`.
pub(crate) const PITCH_ALIGN: u32 = 64;

/// Plane base addresses are passed to libVLC, which uses them for `memcpy`
/// `vmem` and this crate's own alignment check is 32 bytes.
pub(crate) const PTR_ALIGN: usize = 32;

#[repr(C, align(32))]
#[derive(Clone, Copy)]
struct Block([u8; 32]);

/// A single 32-byte-aligned heap allocation of `len` usable bytes.
///
/// `len` is the layout size exposed through the public API; the allocation is
/// rounded up past it so libVLC may write a full `pitches[i]`-strided plane
/// without ever running off the end, even on the final line.
struct Buffer {
    blocks: Box<[Block]>,
    len: usize,
}

impl Buffer {
    /// Allocates `len` usable bytes plus one alignment block of slack.
    fn new(len: usize) -> Self {
        let total = len + PTR_ALIGN;
        Self {
            blocks: vec![Block([0; 32]); total.div_ceil(32)].into_boxed_slice(),
            len,
        }
    }

    fn ptr(&mut self) -> *mut u8 {
        self.blocks.as_mut_ptr().cast()
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: `Block` is exactly 32 bytes with alignment 32 and no padding,
        // so `blocks` covers at least `len` contiguous initialized bytes (the
        // allocation is rounded up beyond `len`), and `&self` keeps the
        // allocation borrowed for the lifetime of the slice.
        unsafe { std::slice::from_raw_parts(self.blocks.as_ptr().cast(), self.len) }
    }
}

/// Plane layout of one negotiated frame.
///
/// `pitches`/`lines` are exactly what was handed to libVLC, so a consumer can
/// walk the buffers the same way libVLC's `memcpy` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaneFormat {
    /// Packed B,G,R,unused byte (libVLC `RV32`, little-endian Windows).
    Rv32,
    /// Semi-planar Y + interleaved UV, 4:2:0 (libVLC `NV12`).
    Nv12,
    /// Planar Y + U + V, 4:2:0 (libVLC `I420`).
    I420,
}

impl PlaneFormat {
    pub fn plane_count(self) -> usize {
        match self {
            PlaneFormat::Rv32 => 1,
            PlaneFormat::Nv12 => 2,
            PlaneFormat::I420 => 3,
        }
    }

    /// Bytes per pixel for each plane, in plane order.
    pub fn pixel_size(self, plane: usize) -> u32 {
        match (self, plane) {
            (_, 0) => match self {
                PlaneFormat::Rv32 => 4,
                PlaneFormat::Nv12 | PlaneFormat::I420 => 1,
            },
            // NV12 interleaves U and V, so its second plane stores 2 bytes
            // per chroma sample pair.
            (PlaneFormat::Nv12, 1) => 2,
            (PlaneFormat::I420, 1 | 2) => 1,
            _ => 0,
        }
    }

    /// Vertical/horizontal chroma sampling denominator (2 => 4:2:0).
    pub fn chroma_shift(self, plane: usize) -> u32 {
        match (self, plane) {
            (PlaneFormat::Nv12 | PlaneFormat::I420, 1 | 2) => 1,
            _ => 0,
        }
    }

    /// The four-character code libVLC expects in the format callback.
    pub fn chroma_fourcc(self) -> &'static [u8; 4] {
        match self {
            PlaneFormat::Rv32 => b"RV32",
            PlaneFormat::Nv12 => b"NV12",
            PlaneFormat::I420 => b"I420",
        }
    }

    /// Reverse of [`PlaneFormat::chroma_fourcc`]; `None` for anything else.
    pub fn from_fourcc(fourcc: &[u8; 4]) -> Option<Self> {
        match fourcc {
            b"RV32" => Some(PlaneFormat::Rv32),
            b"NV12" => Some(PlaneFormat::Nv12),
            b"I420" => Some(PlaneFormat::I420),
            _ => None,
        }
    }
}

/// Layout actually agreed with libVLC for the current media.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegotiatedFormat {
    pub format: PlaneFormat,
    /// True width/height of the decoded video, *not* the requested fallback.
    pub width: u32,
    pub height: u32,
    /// Byte pitch per plane, in plane order; `width * pixel_size` is visible.
    pub pitches: [u32; MAX_PLANES],
    /// Line count per plane, including any padding libVLC asked for.
    pub lines: [u32; MAX_PLANES],
}

impl NegotiatedFormat {
    /// Byte sizes this layout needs per plane, in plane order.
    fn plane_bytes(&self) -> [usize; MAX_PLANES] {
        let mut out = [0usize; MAX_PLANES];
        for (i, bytes) in out.iter_mut().enumerate().take(self.format.plane_count()) {
            *bytes = self.pitches[i] as usize * self.lines[i] as usize;
        }
        out
    }

    /// Fallback used until (and unless) libVLC negotiates something else.
    pub fn rv32(width: u32, height: u32) -> Self {
        let pitch = align_up(width.saturating_mul(4).max(1), PITCH_ALIGN);
        let mut pitches = [0u32; MAX_PLANES];
        let mut lines = [0u32; MAX_PLANES];
        pitches[0] = pitch;
        lines[0] = height;
        Self {
            format: PlaneFormat::Rv32,
            width,
            height,
            pitches,
            lines,
        }
    }

    /// Compute the layout for `format` at `width` x `height`, asking libVLC for
    /// 64-byte-aligned pitches and its own chroma line counts.
    ///
    /// `chroma_lines` carries the line counts libVLC proposed for planes 1..n
    /// during negotiation; when absent (fallback path) the 4:2:0 rule of thumb
    /// `(height + 1) / 2` is used, which matches libVLC's own rounding.
    pub fn for_size(
        format: PlaneFormat,
        width: u32,
        height: u32,
        chroma_lines: Option<&[u32]>,
    ) -> Option<Self> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            return None;
        }
        let mut pitches = [0u32; MAX_PLANES];
        let mut lines = [0u32; MAX_PLANES];

        for plane in 0..format.plane_count() {
            let shift = format.chroma_shift(plane);
            let pixel = format.pixel_size(plane);
            let plane_w = width.div_ceil(1 << shift);
            let plane_h = height.div_ceil(1 << shift);
            let visible = plane_w.checked_mul(pixel)?;
            if visible == 0 || visible > 8192 * 4 {
                return None;
            }
            pitches[plane] = align_up(visible, PITCH_ALIGN);
            lines[plane] = match (plane, chroma_lines) {
                (0, _) => height,
                (p, Some(proposed)) => proposed.get(p - 1).copied().unwrap_or(plane_h).max(plane_h),
                (_, None) => plane_h,
            };
        }

        // Reject layouts whose padded buffer would exceed the same 8192x8192x4
        // envelope the fallback path validates, so a hostile/odd format
        // callback cannot make us allocate an unbounded buffer.
        let bytes = Self {
            format,
            width,
            height,
            pitches,
            lines,
        }
        .plane_bytes();
        let total: usize = bytes.iter().sum();
        if total == 0 || total > 8192 * 8192 * 4 {
            return None;
        }
        Some(Self {
            format,
            width,
            height,
            pitches,
            lines,
        })
    }
}

fn align_up(value: u32, align: u32) -> u32 {
    debug_assert!(align.is_power_of_two());
    value.div_ceil(align) * align
}

struct Slot {
    state: AtomicU8,
    sequence: AtomicU64,
    /// Layout of the frame currently stored in this slot, published together
    /// with READY. Read only by the READING owner.
    published: UnsafeCell<NegotiatedFormat>,
    /// Plane base addresses handed to libVLC. Written only by the WRITING owner
    /// (the vout thread inside `lock_cb`) and read only by the READING owner.
    pixels: UnsafeCell<Buffers>,
}

/// The per-slot plane allocations. Replaced wholesale when the negotiated
/// format changes, never mutated in place while a reader may hold the slot.
struct Buffers {
    planes: [Option<Buffer>; MAX_PLANES],
}

impl Buffers {
    fn from_format(fmt: &NegotiatedFormat) -> Self {
        let sizes = fmt.plane_bytes();
        let mut planes: [Option<Buffer>; MAX_PLANES] = std::array::from_fn(|_| None);
        for (i, slot) in planes.iter_mut().enumerate() {
            // `Buffer::new` adds the alignment slack itself, so the public
            // plane length stays exactly the layout size.
            if sizes[i] > 0 {
                *slot = Some(Buffer::new(sizes[i]));
            }
        }
        Self { planes }
    }

    /// Plane base pointers in libVLC's plane-array order.
    fn plane_ptrs(&mut self) -> [*mut u8; MAX_PLANES] {
        let mut out = [std::ptr::null_mut(); MAX_PLANES];
        for (i, slot) in self.planes.iter_mut().enumerate() {
            out[i] = slot.as_mut().map_or(std::ptr::null_mut(), Buffer::ptr);
        }
        out
    }
}

// SAFETY: pixel access requires owning WRITING or READING, acquired with CAS.
// READY/FREE transitions use release/acquire; the allocations never move while
// a slot's state is anything other than FREE (replacement happens inside
// `lock_cb` while holding WRITING, and only after both slots were quiesced by
// the vout thread itself).
unsafe impl Sync for Slot {}

struct Inner {
    /// Fallback/initial layout; replaced by the negotiated layout when the
    /// vout thread reports a new one.
    layout: std::sync::Mutex<NegotiatedFormat>,
    slots: [Slot; 2],
    delivered: AtomicU64,
    overwritten: AtomicU64,
    starved: AtomicU64,
    watermark: AtomicU64,
    /// Bumped whenever `format_cb` changes the negotiated layout.
    format_generation: AtomicU32,
}

/// Cloneable frame consumer and counters.
///
/// The dimensions returned by [`VideoFrames::width`]/[`VideoFrames::height`]
/// are the *negotiated* ones; call [`VideoFrames::format`] for the full layout.
#[derive(Clone)]
pub struct VideoFrames(Arc<Inner>);

#[derive(Debug, Clone, Copy, Default)]
pub struct FrameCounters {
    pub delivered: u64,
    pub overwritten: u64,
    pub starved: u64,
}

impl VideoFrames {
    /// Creates the double buffer and sets the fallback layout to RV32 at
    /// `width` x `height`.
    ///
    /// This size is only a *fallback*: the true decoded size is negotiated by
    /// libVLC's format callback once media starts and is reported by
    /// [`VideoFrames::format`]. libVLC is never asked to scale to it.
    pub fn new(width: u32, height: u32) -> Result<Self, VlcError> {
        let layout = NegotiatedFormat::for_size(PlaneFormat::Rv32, width, height, None)
            .ok_or(VlcError::InvalidDimensions(width, height))?;
        let slot_layout = NegotiatedFormat::for_size(PlaneFormat::Rv32, width, height, None)
            .ok_or(VlcError::InvalidDimensions(width, height))?;

        Ok(Self(Arc::new(Inner {
            layout: std::sync::Mutex::new(layout),
            slots: std::array::from_fn(|_| Slot {
                state: AtomicU8::new(FREE),
                sequence: AtomicU64::new(0),
                published: UnsafeCell::new(slot_layout),
                pixels: UnsafeCell::new(Buffers::from_format(&slot_layout)),
            }),
            delivered: AtomicU64::new(0),
            overwritten: AtomicU64::new(0),
            starved: AtomicU64::new(0),
            watermark: AtomicU64::new(0),
            format_generation: AtomicU32::new(0),
        })))
    }

    /// Negotiated width (fallback width before the first frame arrives).
    pub fn width(&self) -> u32 {
        self.format().width
    }

    /// Negotiated height (fallback height before the first frame arrives).
    pub fn height(&self) -> u32 {
        self.format().height
    }

    /// Full negotiated layout, including plane pitches/lines.
    pub fn format(&self) -> NegotiatedFormat {
        *self
            .0
            .layout
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Increments each time libVLC negotiates a different layout. A consumer
    /// caching plane geometry can compare generations instead of the layout.
    pub fn format_generation(&self) -> u32 {
        self.0.format_generation.load(Ordering::Acquire)
    }

    pub fn counters(&self) -> FrameCounters {
        FrameCounters {
            delivered: self.0.delivered.load(Ordering::Relaxed),
            overwritten: self.0.overwritten.load(Ordering::Relaxed),
            starved: self.0.starved.load(Ordering::Relaxed),
        }
    }

    /// Non-blocking: returns the latest available frame. Keep leases short;
    /// libVLC discards frames instead of waiting if both slots are unavailable.
    pub fn latest(&self) -> Option<FrameLease> {
        let a = self.0.slots[0].sequence.load(Ordering::Relaxed);
        let b = self.0.slots[1].sequence.load(Ordering::Relaxed);
        let order = if a >= b { [0, 1] } else { [1, 0] };
        for index in order {
            let slot = &self.0.slots[index];
            if slot
                .state
                .compare_exchange(READY, READING, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                let sequence = slot.sequence.load(Ordering::Relaxed);
                if sequence <= self.0.watermark.fetch_max(sequence, Ordering::Relaxed) {
                    self.0.overwritten.fetch_add(1, Ordering::Relaxed);
                    slot.state.store(FREE, Ordering::Release);
                    continue;
                }
                // SAFETY: we own the slot in READING, so the only writer of
                // `published` (the vout thread, under WRITING) cannot run until
                // this lease is dropped. `NegotiatedFormat` is `Copy`, so the
                // value is snapshotted out here rather than borrowed.
                let layout = unsafe { *slot.published.get() };
                return Some(FrameLease {
                    frames: self.clone(),
                    index,
                    layout,
                });
            }
        }
        None
    }
}

/// Exclusive, read-only ownership of one decoded frame. Dropping releases it.
pub struct FrameLease {
    frames: VideoFrames,
    index: usize,
    /// Layout of the frame in this slot, snapshotted when the lease was taken.
    /// A later renegotiation cannot change what this lease reports, and plane
    /// access is clamped to it, so a lease can never expose bytes outside the
    /// allocation that was live when its frame was published.
    layout: NegotiatedFormat,
}

impl FrameLease {
    /// Layout of the leased frame, fixed for the lifetime of the lease.
    pub fn format(&self) -> NegotiatedFormat {
        self.layout
    }

    pub fn sequence(&self) -> u64 {
        self.frames.0.slots[self.index]
            .sequence
            .load(Ordering::Relaxed)
    }

    /// The asked-for plane, or `None` when the format has fewer planes.
    ///
    /// With a [`PlaneFormat::Nv12`]/[`PlaneFormat::I420`] lease, plane 0 is Y
    /// and planes 1/2 are chroma. Use [`FrameLease::format`] for the matching
    /// pitches, since the visible width is not necessarily the pitch. The slice
    /// is truncated to this lease's layout, so a slot that was grown for a
    /// newer, larger frame never yields a slice longer than `pitches * lines`.
    pub fn plane(&self, plane: usize) -> Option<&[u8]> {
        if plane >= self.layout.format.plane_count() || plane >= MAX_PLANES {
            return None;
        }
        let want = self.layout.pitches[plane] as usize * self.layout.lines[plane] as usize;
        // SAFETY: the lease exclusively owns READING. `Buffers` is replaced only
        // by `resize_slots`/`resize_one`, which run on the vout thread and now
        // touch a slot only when it is FREE, or from `lock_cb` while it holds
        // the slot in WRITING. A slot this lease owns is neither, so the
        // allocation behind `pixels` is exactly the one `self.layout` describes,
        // and it outlives the borrow because the slot stays READING until this
        // lease drops. The clamp below is defence in depth against a caller
        // pairing this lease with a mismatched layout.
        let buffers = unsafe { &*self.frames.0.slots[self.index].pixels.get() };
        let bytes = buffers.planes[plane].as_ref().map(Buffer::bytes)?;
        // Never hand out more than the allocation actually holds.
        Some(&bytes[..want.min(bytes.len())])
    }

    /// RV32 on Windows x64: B, G, R, unused byte. Do not treat the last byte as
    /// alpha. Returns an empty slice for planar formats.
    pub fn bgra_bytes(&self) -> &[u8] {
        self.plane(0).unwrap_or(&[])
    }
}

impl Drop for FrameLease {
    fn drop(&mut self) {
        self.frames.0.slots[self.index]
            .state
            .store(FREE, Ordering::Release);
    }
}

pub(crate) struct VideoBridge {
    frames: VideoFrames,
    /// Fallback chroma tried when the negotiated one cannot be represented.
    fallback: NegotiatedFormat,
}

impl VideoBridge {
    pub(crate) fn new(frames: VideoFrames) -> Box<Self> {
        let fallback = NegotiatedFormat::rv32(frames.width(), frames.height());
        Box::new(Self { frames, fallback })
    }
}

struct Picture {
    frames: VideoFrames,
    index: Option<usize>,
    /// Layout libVLC is writing into the planes it was handed for this frame.
    /// Published into the slot by `display_cb` so a lease can report it back.
    layout: NegotiatedFormat,
    /// Fallback buffers used when both slots are already leased. libVLC still
    /// writes a full frame here (it must never receive a null plane), and the
    /// frame is simply not published.
    scratch: Option<Box<Buffers>>,
}

// SAFETY: `Picture` is created by `lock_cb` on the vout thread and passed back
// to `display_cb` on the same vout thread; libVLC 3.0 vmem.c never moves it
// between threads. The raw pointers it holds are only dereferenced behind that
// single-threaded Prepare/Display contract.
unsafe impl Send for Picture {}

/// Resize both slots to `target` if they do not already match.
///
/// # Safety
/// Must only be called from the vout thread while it holds the slot in WRITING
/// (or before any frame has been produced). Both slots belong to this vout:
/// `lock_cb` transitions a FREE or READY slot to WRITING, and the vout thread
/// is the only producer, so a slot in WRITING here cannot also be READY.
///
/// Only `FREE` slots are resized eagerly. A slot that is `READY` (waiting to be
/// read) or `READING` (a reader holds it) keeps its allocation and is grown
/// lazily by [`resize_slots`]'s caller — `lock_cb` calls [`resize_one`] after it
/// has exclusively acquired the slot. That keeps reallocation on the vout
/// thread and out of any window where a reader could observe it.
unsafe fn resize_slots(frames: &VideoFrames, target: &NegotiatedFormat) {
    for slot in &frames.0.slots {
        if slot.state.load(Ordering::Acquire) != FREE {
            continue;
        }
        // SAFETY: called from the vout thread, which owns the write side of the
        // bridge. Only a FREE slot reaches here, and the vout thread is the only
        // producer, so this slot is exclusively ours: no reader can hold it.
        let buffers = unsafe { &mut *slot.pixels.get() };
        // SAFETY: the slot is exclusively ours per the comment above.
        unsafe { resize_one(buffers, target) };
    }
}

/// Grow `buffers` in place to `target` if it cannot already hold a frame.
///
/// # Safety
/// Caller must hold the slot exclusively (FREE or WRITING); see `resize_slots`.
unsafe fn resize_one(buffers: &mut Buffers, target: &NegotiatedFormat) {
    if !has_capacity(buffers, target) {
        *buffers = Buffers::from_format(target);
    }
}

/// True when every plane of `target` has an allocation large enough for it.
fn has_capacity(buffers: &Buffers, target: &NegotiatedFormat) -> bool {
    (0..MAX_PLANES).all(|i| {
        let want = target.pitches[i] as usize * target.lines[i] as usize;
        match &buffers.planes[i] {
            Some(b) => want == 0 || b.len >= want,
            None => want == 0,
        }
    })
}

/// libVLC format callback: decide the chroma, size and plane geometry.
///
/// # `opaque` ABI
/// `libvlc_media_player.h` declares this parameter as `void **opaque`, "pointer
/// to the private pointer passed to `libvlc_video_set_callbacks()` [IN/OUT]".
/// It is therefore a pointer to the *slot holding* our private pointer, not the
/// private pointer itself: the bridge is reached with one dereference
/// (`*opaque`). Treating the slot's own address as a `VideoBridge` is the
/// use-after-free/UB this code previously had.
///
/// Because the parameter is `[IN/OUT]`, libVLC permits the callback to replace
/// the private pointer. We deliberately do **not**: `lock_cb`, `display_cb` and
/// the cleanup callback all receive the value from `set_callbacks`, so the slot
/// must keep holding that same `VideoBridge` for the whole vout lifetime.
///
/// `vmem.c` calls this once per vout, before the first `lock`. Returning 0
/// makes the vout fail, so this always returns at least one plane.
unsafe extern "C" fn format_cb(
    opaque: *mut *mut c_void,
    chroma: *mut std::ffi::c_char,
    width: *mut std::os::raw::c_uint,
    height: *mut std::os::raw::c_uint,
    pitches: *mut std::os::raw::c_uint,
    lines: *mut std::os::raw::c_uint,
) -> std::os::raw::c_uint {
    // SAFETY: `opaque` is the `void **` slot libVLC initialized from the
    // private pointer passed to `libvlc_video_set_callbacks`, which is a live
    // boxed `VideoBridge` owned by `MediaPlayer` and kept alive until after
    // vout teardown. One dereference therefore yields that bridge.
    let bridge = unsafe { &*(*opaque).cast::<VideoBridge>() };
    let frames = &bridge.frames;

    // libVLC tells us the decoder's native size here. This is the value the
    // app needs for aspect ratio; no scaling is requested by returning it.
    // SAFETY: `width`/`height` are non-null out-pointers supplied by `vmem.c`.
    let (src_w, src_h) = unsafe { (*width, *height) };
    // libVLC's proposed chroma. `vmem.c` ignores it when choosing a new one,
    // but `vlc_fourcc_GetCodecFromString` is applied to whatever we write back,
    // so this is informational: it tells us what the decoder would have
    // produced (e.g. an opaque D3D11/DXVA2 surface when hardware decoding is
    // on), which we cannot consume and therefore deliberately override.
    // SAFETY: `vmem.c` copies the incoming chroma into `char chroma[5]` and
    // NUL-terminates it before calling here, so bytes 0..=3 are readable.
    let incoming: [u8; 4] = unsafe {
        let p = chroma.cast::<u8>();
        [*p, *p.add(1), *p.add(2), *p.add(3)]
    };

    // Negotiation order:
    // 1. NV12 / I420 — planar YUV at 12 bits/pixel, the point of using the
    //    format-callback API at all, and what the app's plane consumer expects.
    //    NV12 first because its single interleaved UV plane needs no
    //    de-interleave on upload.
    // 2. Whatever libVLC proposed, if it is a format we can consume (e.g. a
    //    decoder that already produces packed RV32) — avoids a needless
    //    conversion by libVLC.
    // 3. RV32 unconditionally, so a failed negotiation never leaves the user
    //    with a black screen.
    let mut preference = vec![PlaneFormat::Nv12, PlaneFormat::I420];
    if let Some(incoming) = PlaneFormat::from_fourcc(&incoming) {
        if !preference.contains(&incoming) {
            preference.push(incoming);
        }
    }
    if !preference.contains(&PlaneFormat::Rv32) {
        preference.push(PlaneFormat::Rv32);
    }
    let negotiated = preference
        .into_iter()
        .find_map(|candidate| NegotiatedFormat::for_size(candidate, src_w, src_h, None));

    let Some(fmt) = negotiated else {
        // Cannot happen for the fallback, but never return 0 planes: that would
        // make libVLC fail the whole vout (`vmem.c` treats it as "no pictures").
        let fallback = &bridge.fallback;
        // SAFETY: `vmem.c` supplies these five out-pointers with the shapes its
        // header contract describes; see `write_planes`.
        unsafe { write_planes(fallback, chroma, width, height, pitches, lines) };
        // SAFETY: exclusive write side of the bridge; see `resize_slots`.
        unsafe { resize_slots(frames, fallback) };
        publish_format(frames, *fallback);
        return fallback.format.plane_count() as std::os::raw::c_uint;
    };

    // SAFETY: as above; `vmem.c` supplies the five out-pointers.
    unsafe { write_planes(&fmt, chroma, width, height, pitches, lines) };
    // Publish before resizing so a reader that observes the new generation also
    // sees buffers sized for it; `lock_cb` additionally grows a slot lazily if a
    // reader held it during the resize.
    publish_format(frames, fmt);
    // SAFETY: exclusive write side of the bridge; see `resize_slots`.
    unsafe { resize_slots(frames, &fmt) };
    if pipeline_trace() {
        eprintln!(
            "vfm: vout format proposed={} src={}x{} -> chroma={} pitches={:?} lines={:?}",
            String::from_utf8_lossy(&incoming),
            src_w,
            src_h,
            String::from_utf8_lossy(fmt.format.chroma_fourcc()),
            &fmt.pitches[..fmt.format.plane_count()],
            &fmt.lines[..fmt.format.plane_count()],
        );
    }

    // libVLC keeps the native dimensions we echo back; only the chroma is ours.
    fmt.format.plane_count() as std::os::raw::c_uint
}

/// Copy a negotiated layout into libVLC's out-parameters.
///
/// libVLC writes `chroma` back with `char chroma[5]`, `memset`s the pitch/line
/// arrays to `PICTURE_PLANE_MAX` entries and then reads only
/// `PICTURE_PLANE_MAX` of each, so writing `MAX_PLANES` entries is exact.
///
/// # Safety
/// `chroma` must point at a writable 5-byte buffer, and `pitches`/`lines` at
/// writable arrays of at least `MAX_PLANES` `c_uint`, as `vmem.c` provides.
unsafe fn write_planes(
    fmt: &NegotiatedFormat,
    chroma: *mut std::ffi::c_char,
    width: *mut std::os::raw::c_uint,
    height: *mut std::os::raw::c_uint,
    pitches: *mut std::os::raw::c_uint,
    lines: *mut std::os::raw::c_uint,
) {
    // SAFETY: per this function's contract, `chroma` points at libVLC's
    // `char chroma[5]` buffer; we write exactly its five bytes (four code bytes
    // plus the NUL terminator `vlc_fourcc_GetCodecFromString` requires).
    unsafe {
        let dst = chroma.cast::<u8>();
        let code = fmt.format.chroma_fourcc();
        for (i, b) in code.iter().enumerate() {
            *dst.add(i) = *b;
        }
        *dst.add(4) = 0;
        *width = fmt.width;
        *height = fmt.height;
        for i in 0..MAX_PLANES {
            *pitches.add(i) = fmt.pitches[i];
            *lines.add(i) = fmt.lines[i];
        }
    }
}

/// Temporary phase-3 diagnostics: set `VFM_TRACE_PIPELINE=1` to report the vout
/// negotiation and the first callback invocations, so a "no frames" report can
/// be pinned to a stage (format / lock / display) instead of guessed at.
pub fn pipeline_trace() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VFM_TRACE_PIPELINE").is_some())
}

static TRACE_LOCKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static TRACE_DISPLAYS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Record the negotiated layout and bump its generation if it changed.
fn publish_format(frames: &VideoFrames, fmt: NegotiatedFormat) {
    let mut layout = frames
        .0
        .layout
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if *layout != fmt {
        *layout = fmt;
        frames.0.format_generation.fetch_add(1, Ordering::Release);
    }
}

unsafe extern "C" fn lock_cb(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void {
    // SAFETY: opaque is a boxed bridge retained until stop/release joins vout.
    let bridge = unsafe { &*opaque.cast::<VideoBridge>() };
    let frames = &bridge.frames;
    let mut index = None;
    for state in [FREE, READY] {
        for (i, slot) in frames.0.slots.iter().enumerate() {
            if slot
                .state
                .compare_exchange(state, WRITING, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                if state == READY {
                    frames.0.overwritten.fetch_add(1, Ordering::Relaxed);
                }
                index = Some(i);
                break;
            }
        }
        if index.is_some() {
            break;
        }
    }

    let layout = frames.format();
    if pipeline_trace() {
        let n = TRACE_LOCKS.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 3 {
            eprintln!(
                "vfm: vout lock #{n} {}x{} slot={:?}",
                layout.width, layout.height, index
            );
        }
    }
    let mut picture = Box::new(Picture {
        frames: frames.clone(),
        index,
        layout,
        scratch: None,
    });

    if let Some(i) = index {
        // SAFETY: we own this slot in WRITING, so no reader holds it and no
        // other writer can touch `pixels`; the plane pointers therefore stay
        // valid until `display_cb` publishes the slot.
        let buffers = unsafe { &mut *frames.0.slots[i].pixels.get() };
        // A slot skipped by `resize_slots` because a reader held it is grown
        // here, still under WRITING, before its pointers are handed out.
        // SAFETY: this slot is exclusively ours (WRITING).
        unsafe { resize_one(buffers, &layout) };
        let ptrs = buffers.plane_ptrs();
        // SAFETY: `planes` is libVLC's `void *planes[PICTURE_PLANE_MAX]`
        // out-array and we write exactly that many entries.
        unsafe {
            for (i, p) in ptrs.iter().enumerate() {
                *planes.add(i) = p.cast();
            }
        }
        // Planes 1..n exist whenever the negotiated chroma is planar; a
        // mismatch would mean the buffer was not resized for this format.
        debug_assert!(
            (0..layout.format.plane_count()).all(|p| !ptrs[p].is_null()),
            "negotiated format has unallocated planes"
        );
    } else {
        frames.0.starved.fetch_add(1, Ordering::Relaxed);
        // Both slots are leased: give libVLC real, correctly sized scratch
        // memory so its `memcpy` never targets a null (or undersized) plane.
        // The frame is dropped at display time instead of being published.
        let scratch = picture
            .scratch
            .insert(Box::new(Buffers::from_format(&layout)));
        let mut ptrs = scratch.plane_ptrs();
        // SAFETY: same out-array contract as the branch above.
        unsafe {
            for (i, p) in ptrs.iter_mut().enumerate() {
                *planes.add(i) = p.cast();
            }
        }
    }

    Box::into_raw(picture).cast()
}

unsafe extern "C" fn display_cb(_opaque: *mut c_void, picture: *mut c_void) {
    // SAFETY: each picture is created by lock, then displayed exactly once by
    // libVLC 3.0 vmem.c Prepare/Display. Display follows completion of the copy.
    let picture = unsafe { Box::from_raw(picture.cast::<Picture>()) };
    if pipeline_trace() {
        let n = TRACE_DISPLAYS.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 3 || n.is_multiple_of(300) {
            eprintln!(
                "vfm: vout display #{n} {}x{}",
                picture.layout.width, picture.layout.height
            );
        }
    }
    let sequence = picture.frames.0.delivered.fetch_add(1, Ordering::Relaxed) + 1;
    if let Some(index) = picture.index {
        let slot = &picture.frames.0.slots[index];
        slot.sequence.store(sequence, Ordering::Relaxed);
        // Publish the layout before READY, so a reader that observes READY also
        // observes the geometry that matches the pixels in this slot.
        // SAFETY: we still own this slot (it is in WRITING until the state
        // store below), so no reader can be reading `published` concurrently.
        unsafe { *slot.published.get() = picture.layout };
        slot.state.store(READY, Ordering::Release);
    }
}

// 2HY's resolved-symbol fields are raw fn pointers (no Option), so the
// deliberately-absent unlock/cleanup callbacks pass explicit no-ops: the
// lease model never unlocks between lock and display, and the bridge lives
// until player stop/release.
unsafe extern "C" fn noop_unlock(
    _opaque: *mut c_void,
    _picture: *mut c_void,
    _planes: *mut *mut c_void,
) {
}

unsafe extern "C" fn noop_cleanup(_opaque: *mut *mut c_void) {}

pub(crate) fn install(api: &sys::VlcApi, mp: *mut c_void, bridge: &VideoBridge) {
    let opaque = std::ptr::from_ref(bridge).cast_mut().cast::<c_void>();
    // SAFETY: mp is live; opaque is stable until player stop/release. Lock and
    // display callbacks are always installed together, the format callback is
    // called once per vout before any lock, and every pixel buffer is
    // 32-byte aligned. `libvlc_video_set_format_callbacks` supersedes
    // `libvlc_video_set_format`, so the latter is deliberately not called: the
    // negotiated size is the source size, never a forced scale target.
    unsafe {
        (api.video_set_callbacks)(mp, lock_cb, noop_unlock, display_cb, opaque);
        (api.video_set_format_callbacks)(mp, format_cb, noop_cleanup);
    }
    if pipeline_trace() {
        eprintln!("vfm: vout callbacks installed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_char;

    fn deliver(bridge: &VideoBridge, value: u8) {
        let opaque = std::ptr::from_ref(bridge).cast_mut().cast();
        let mut planes = [std::ptr::null_mut(); MAX_PLANES];
        // SAFETY: simulate the vmem lock → copy → display contract with a live
        // bridge, using the same plane array shape libVLC passes.
        unsafe {
            let picture = lock_cb(opaque, planes.as_mut_ptr());
            let fmt = bridge.frames.format();
            // libVLC memcpys a full frame into every plane, so a published
            // frame must always have real, correctly sized buffers — including
            // on the starved path, where they are scratch rather than shared.
            for (p, plane) in planes.iter().enumerate().take(fmt.format.plane_count()) {
                assert!(!plane.is_null(), "plane {p} unallocated");
                assert_eq!(*plane as usize % PTR_ALIGN, 0, "plane {p} misaligned");
                std::ptr::write_bytes(
                    plane.cast::<u8>(),
                    value,
                    fmt.pitches[p] as usize * fmt.lines[p] as usize,
                );
            }
            display_cb(opaque, picture);
        }
    }

    /// Drives `format_cb` with the real libVLC calling convention and returns
    /// what it decided.
    ///
    /// `libvlc_media_player.h` passes `void **opaque` = "pointer to the private
    /// pointer passed to `libvlc_video_set_callbacks()`". So the test must hold
    /// the bridge in a local variable and pass the *address of that variable*:
    /// passing the bridge address directly is precisely the bug this test
    /// exists to catch.
    fn negotiate(
        bridge: &VideoBridge,
        incoming: &[u8; 4],
        w: u32,
        h: u32,
    ) -> (u32, [u32; 4], [u32; 4]) {
        let mut chroma = [0 as c_char; 5];
        for (i, b) in incoming.iter().enumerate() {
            chroma[i] = *b as c_char;
        }
        let mut width = w;
        let mut height = h;
        let mut pitches = [0u32; MAX_PLANES];
        let mut lines = [0u32; MAX_PLANES];

        // The private-pointer slot as libVLC maintains it, seeded from the
        // value originally passed to `libvlc_video_set_callbacks`.
        let mut private: *mut c_void = std::ptr::from_ref(bridge).cast_mut().cast();

        // SAFETY: replicates vmem.c's Open() call site: a live bridge in the
        // private slot and live out-pointers valid for the duration of the call.
        let planes = unsafe {
            format_cb(
                &mut private,
                chroma.as_mut_ptr(),
                &mut width,
                &mut height,
                pitches.as_mut_ptr(),
                lines.as_mut_ptr(),
            )
        };

        // The [IN/OUT] slot must still hold our bridge so the later lock,
        // display and cleanup callbacks keep casting to `VideoBridge`.
        assert_eq!(
            private,
            std::ptr::from_ref(bridge).cast_mut().cast::<c_void>(),
            "format_cb must not replace the private pointer"
        );
        // vmem.c writes the negotiated chroma into its 5-byte buffer and reads
        // it back as a NUL-terminated FourCC string.
        assert_eq!(chroma[4], 0, "chroma must be NUL terminated");
        let negotiated_chroma: [u8; 4] = [
            chroma[0] as u8,
            chroma[1] as u8,
            chroma[2] as u8,
            chroma[3] as u8,
        ];
        assert!(
            matches!(
                negotiated_chroma,
                [b'N', b'V', b'1', b'2'] | [b'I', b'4', b'2', b'0'] | [b'R', b'V', b'3', b'2']
            ),
            "unexpected negotiated chroma {negotiated_chroma:?}"
        );
        assert_eq!(width, bridge.frames.format().width);
        assert_eq!(height, bridge.frames.format().height);
        (planes, pitches, lines)
    }

    /// Pins the `void **opaque` convention documented in
    /// `libvlc_media_player.h` for `libvlc_video_format_cb`.
    ///
    /// The callback receives the address of the slot that holds the private
    /// pointer, so it must dereference once. If this test ever crashes with an
    /// access violation, `format_cb` has regressed to treating the slot's own
    /// address as a `VideoBridge`.
    #[test]
    fn format_callback_abi_dereferences_the_private_pointer_slot() {
        let frames = VideoFrames::new(8, 8).unwrap();
        let bridge = VideoBridge::new(frames.clone());
        let bridge_ptr: *mut c_void = std::ptr::from_ref(&*bridge).cast_mut().cast();

        // Incoming (decoder-native) size, and a sentinel layout the callback
        // must overwrite.
        let mut chroma = [0x7f as c_char; 5];
        let mut width = 640u32;
        let mut height = 480u32;
        let mut pitches = [0u32; MAX_PLANES];
        let mut lines = [0u32; MAX_PLANES];

        // Slot holding the private pointer, as libVLC seeds it from
        // `libvlc_video_set_callbacks`.
        let mut private: *mut c_void = bridge_ptr;

        // SAFETY: `private` holds a live `VideoBridge`, every out-pointer is a
        // live local with libVLC's documented shape, and the call is on this
        // thread exactly as vmem.c's Open() does it.
        let planes = unsafe {
            format_cb(
                &mut private,
                chroma.as_mut_ptr(),
                &mut width,
                &mut height,
                pitches.as_mut_ptr(),
                lines.as_mut_ptr(),
            )
        };

        let fmt = frames.format();
        assert_eq!(planes as usize, fmt.format.plane_count());
        assert_eq!(private, bridge_ptr, "private pointer must be left intact");
        // The callback must have published the layout and echoed it back.
        assert_eq!((width, height), (fmt.width, fmt.height));
        assert_eq!((width, height), (640, 480));
        assert_eq!(chroma[4], 0);
        assert_eq!(pitches[0], fmt.pitches[0]);
        assert_eq!(lines[0], fmt.lines[0]);
    }

    #[test]
    fn format_callback_reports_true_source_size_not_fallback() {
        // Fallback is tiny; the "decoder" says 4K. libVLC must be told 4K and
        // VideoFrames must report 4K — this is the auto-size fix.
        let frames = VideoFrames::new(16, 16).unwrap();
        let bridge = VideoBridge::new(frames.clone());
        let (planes, pitches, lines) = negotiate(&bridge, b"RV32", 3840, 2160);

        assert_eq!(planes, 2, "expected NV12 (2 planes)");
        let fmt = frames.format();
        assert_eq!(fmt.format, PlaneFormat::Nv12);
        assert_eq!((fmt.width, fmt.height), (3840, 2160));
        assert_eq!((frames.width(), frames.height()), (3840, 2160));
        assert_eq!(pitches[0] % PITCH_ALIGN, 0);
        assert_eq!(pitches[0], 3840);
        assert_eq!(lines[0], 2160);
        // 4:2:0 chroma: half height, 2 bytes/sample pair, 64-aligned pitch.
        assert_eq!(pitches[1], 3840);
        assert_eq!(lines[1], 1080);
        assert_eq!(frames.format_generation(), 1);
    }

    #[test]
    fn planar_pitches_are_64_aligned_for_odd_sizes() {
        // 1920x1082 exercises the 64-byte pitch rounding and odd chroma height.
        let frames = VideoFrames::new(16, 16).unwrap();
        let bridge = VideoBridge::new(frames.clone());
        negotiate(&bridge, b"RV32", 1920, 1082);
        let fmt = frames.format();
        for plane in 0..fmt.format.plane_count() {
            assert_eq!(
                fmt.pitches[plane] % PITCH_ALIGN,
                0,
                "plane {plane} pitch {} is not 64-aligned",
                fmt.pitches[plane]
            );
        }
        // 1082 -> chroma height 541, then rounded up to the 64-aligned line
        // count libVLC itself would compute (541 -> 544 is not required by the
        // callback, but the pitch alignment is).
        assert_eq!(fmt.lines[0], 1082);
        assert_eq!(fmt.lines[1], 541);
        // Odd widths round the chroma pitch up to the alignment.
        let frames2 = VideoFrames::new(16, 16).unwrap();
        let bridge2 = VideoBridge::new(frames2.clone());
        negotiate(&bridge2, b"RV32", 1918, 1080);
        let fmt2 = frames2.format();
        assert_eq!(fmt2.pitches[0], 1920);
        assert_eq!(fmt2.pitches[1], 1920);
    }

    #[test]
    fn negotiation_survives_hardware_decode_chroma_and_still_returns_planes() {
        // With hardware decoding libVLC may hand us an opaque/GPU chroma
        // (DXVA2/D3D11VA) or something else entirely. Whatever arrives, the
        // callback must return a usable plane count and never 0.
        let frames = VideoFrames::new(16, 16).unwrap();
        let bridge = VideoBridge::new(frames.clone());
        for incoming in [b"DXA9", b"DX11", b"YUY2", b"\0\0\0\0", b"BOGU"] {
            let (planes, pitches, _) = negotiate(&bridge, incoming, 1280, 720);
            assert!(planes >= 1, "returning 0 planes fails the vout");
            // Always a planar format we can consume, never opaque GPU memory.
            assert!(matches!(
                frames.format().format,
                PlaneFormat::Nv12 | PlaneFormat::I420
            ));
            assert_eq!((frames.width(), frames.height()), (1280, 720));
            assert!(pitches[0] >= 1280);
            assert_eq!(pitches[0] % PITCH_ALIGN, 0);
        }
    }

    #[test]
    fn negotiated_size_change_resizes_buffers_without_freeing_a_reader() {
        let frames = VideoFrames::new(16, 16).unwrap();
        let bridge = VideoBridge::new(frames.clone());

        // 720p negotiated, then read (lease held).
        negotiate(&bridge, b"RV32", 1280, 720);
        deliver(&bridge, 7);
        let held = frames.latest().unwrap();
        assert_eq!(held.format().width, 1280);
        assert_eq!(held.plane(0).unwrap().len(), 1280 * 720);

        // Renegotiate to 4K while the reader holds a lease. The held lease still
        // sees its own (1280x720) layout, and no buffer it points at is freed.
        negotiate(&bridge, b"RV32", 3840, 2160);
        assert_eq!(held.plane(0).unwrap().len(), 1280 * 720);
        assert!(held.plane(0).unwrap().iter().all(|b| *b == 7));

        // The other slot was grown to the new size and can carry 4K.
        deliver(&bridge, 9);
        drop(held);
        let fresh = frames.latest().unwrap();
        assert_eq!(fresh.format().width, 3840);
        assert_eq!(fresh.plane(0).unwrap().len(), 3840 * 2160);
    }

    #[test]
    fn rv32_fallback_path_still_works() {
        let frames = VideoFrames::new(4, 4).unwrap();
        let bridge = VideoBridge::new(frames.clone());
        // Fallback layout before any negotiation is RV32 at the requested size.
        assert_eq!(frames.format().format, PlaneFormat::Rv32);
        assert_eq!(PITCH_ALIGN, 64);
        assert_eq!(frames.format().pitches[0], 64);
        deliver(&bridge, 3);
        let frame = frames.latest().unwrap();
        assert_eq!(frame.format().format.plane_count(), 1);
        assert!(frame.plane(1).is_none(), "RV32 has a single plane");
        // Visible rows are the first 4*4 bytes of the 64-byte-pitched buffer.
        let plane = frame.plane(0).unwrap();
        assert_eq!(plane.len(), 64 * 4);
        assert!(plane[..16].iter().all(|b| *b == 3));
        assert!(frame.bgra_bytes().iter().take(16).all(|b| *b == 3));
    }

    #[test]
    fn reader_is_not_overwritten_and_backlog_is_bounded() {
        let frames = VideoFrames::new(4, 4).unwrap();
        let bridge = VideoBridge::new(frames.clone());
        deliver(&bridge, 1);
        let first = frames.latest().unwrap();
        deliver(&bridge, 2);
        deliver(&bridge, 3);
        assert!(first.bgra_bytes().iter().take(16).all(|b| *b == 1));
        let latest = frames.latest().unwrap();
        assert!(latest.bgra_bytes().iter().take(16).all(|b| *b == 3));
        deliver(&bridge, 4);
        assert_eq!(frames.counters().starved, 1);
        assert_eq!(frames.counters().overwritten, 1);
        drop(first);
        drop(latest);
        deliver(&bridge, 5);
        assert!(frames
            .latest()
            .unwrap()
            .bgra_bytes()
            .iter()
            .take(16)
            .all(|b| *b == 5));
    }

    #[test]
    fn latest_never_returns_an_obsolete_frame() {
        let frames = VideoFrames::new(4, 4).unwrap();
        let bridge = VideoBridge::new(frames.clone());
        deliver(&bridge, 1);
        deliver(&bridge, 2);
        assert_eq!(frames.latest().unwrap().sequence(), 2);
        assert!(frames.latest().is_none());
        assert_eq!(frames.counters().overwritten, 1);
    }

    #[test]
    fn concurrent_delivery_never_tears_a_read_lease() {
        let frames = VideoFrames::new(4, 4).unwrap();
        let writer_frames = frames.clone();
        let writer = std::thread::spawn(move || {
            let bridge = VideoBridge::new(writer_frames);
            for value in 0..10_000 {
                deliver(&bridge, (value % 255) as u8);
            }
        });
        let mut sequence = 0;
        while !writer.is_finished() {
            if let Some(frame) = frames.latest() {
                assert!(frame.sequence() > sequence);
                sequence = frame.sequence();
                let bytes = frame.plane(0).unwrap();
                // The pitch is 64, so the visible 16 bytes of each 4-row frame
                // are a run of one value; check the whole plane is uniform for
                // the 4x4 fallback layout.
                let visible = frame.format().pitches[0] as usize * 4;
                assert!(bytes[..visible].iter().all(|v| *v == bytes[0]));
            }
            std::thread::yield_now();
        }
        writer.join().unwrap();
        assert_eq!(frames.counters().delivered, 10_000);
    }

    #[test]
    fn dimensions_are_validated() {
        assert!(VideoFrames::new(0, 1080).is_err());
        assert!(VideoFrames::new(9000, 1).is_err());
        assert!(NegotiatedFormat::for_size(PlaneFormat::Nv12, 0, 100, None).is_none());
        assert!(NegotiatedFormat::for_size(PlaneFormat::I420, 9000, 100, None).is_none());
    }

    #[test]
    fn fourcc_round_trips() {
        for fmt in [PlaneFormat::Rv32, PlaneFormat::Nv12, PlaneFormat::I420] {
            assert_eq!(PlaneFormat::from_fourcc(fmt.chroma_fourcc()), Some(fmt));
        }
        assert_eq!(PlaneFormat::from_fourcc(b"DX11"), None);
    }
}
