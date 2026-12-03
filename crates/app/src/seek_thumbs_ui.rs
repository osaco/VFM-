//! Seek-bar hover thumbnails: decode cache plus the headless libVLC grabber.
//!
//! Extracted from `main.rs` as the first step of splitting the shell into controllers.
//! The grabber owns all of its state (cache, in-flight request, current media, hovered
//! bucket) and exposes only `new`, `set_hovering`, `clear_hovering` and `request`.
//!
//! Frames are grabbed by a one-shot libVLC player whose video callbacks write into a
//! `FrameSwap` instead of a window, so no picture-in-picture or extra HWND ever appears.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::Image;
use vlc_wrapper::{Instance, PixelFormat};

use crate::on_ui_thread;
use crate::PlayerWindow;

thread_local! {
    /// Decoded seek thumbnails, keyed by cache file. `slint::Image` is neither `Send` nor
    /// `Sync`, so this lives on the UI thread and the worker only ever hands back a path.
    /// Without it every hover event re-read and re-decoded the PNG from disk.
    static SEEK_THUMB_IMAGES: RefCell<std::collections::HashMap<PathBuf, Image>> =
        RefCell::new(std::collections::HashMap::new());
}

/// Decode a cached thumbnail once and reuse it. Returns None if the file cannot be read.
pub(crate) fn decode_cached(path: &Path) -> Option<Image> {
    SEEK_THUMB_IMAGES.with(|map| {
        let mut map = map.borrow_mut();
        if let Some(img) = map.get(path) {
            return Some(img.clone());
        }
        let img = Image::load_from_path(path).ok()?;
        // A 480x270 RGBA frame is ~0.5 MB; 32 buckets per file stays well under that budget.
        if map.len() >= 512 {
            map.clear();
        }
        map.insert(path.to_path_buf(), img.clone());
        Some(img)
    })
}

/// Headless producer for the seek-bar hover thumbnails. The hover callback reads the cache;
/// this is the other half — a one-shot libVLC player whose video frames land in callbacks
/// instead of a window, so no picture-in-picture or extra HWND ever appears.
#[derive(Clone)]
pub(crate) struct SeekGrabber {
    cache: Arc<vfm_core::SeekThumbnailCache>,
    /// At most one grab in flight. A newer hover cancels the older one.
    active: Arc<Mutex<Option<(PathBuf, i64, vfm_core::GrabCancellation)>>>,
    /// Guards against showing a frame from the file the user just left.
    current: Arc<Mutex<PathBuf>>,
    /// Bucket the pointer is over right now, so a late frame cannot pop over a different one.
    hovering: Arc<Mutex<Option<(PathBuf, i64)>>>,
}

impl SeekGrabber {
    pub(crate) fn new(
        cache: Arc<vfm_core::SeekThumbnailCache>,
        current: Arc<Mutex<PathBuf>>,
    ) -> Self {
        Self {
            cache,
            active: Arc::new(Mutex::new(None)),
            current,
            hovering: Arc::new(Mutex::new(None)),
        }
    }

    pub(crate) fn set_hovering(&self, media: &Path, bucket: i64) {
        *self.hovering.lock().unwrap() = Some((media.to_path_buf(), bucket));
    }

    pub(crate) fn clear_hovering(&self) {
        *self.hovering.lock().unwrap() = None;
    }

    /// A cached frame for this media and bucket, if one was already grabbed.
    pub(crate) fn cached(&self, media: &Path, bucket: i64) -> Option<PathBuf> {
        self.cache.get(media, bucket)
    }

    /// Whether the pointer is still over the bucket that produced `path`'s frame.
    fn is_still_hovering(&self, media: &Path, bucket: i64) -> bool {
        self.hovering
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|(p, t)| p == media && *t == bucket)
    }

    pub(crate) fn request(&self, media: PathBuf, time_ms: i64, ui: slint::Weak<PlayerWindow>) {
        let cancel;
        {
            let mut active = self.active.lock().unwrap();
            if active
                .as_ref()
                .is_some_and(|(p, t, _)| *p == media && *t == time_ms)
            {
                return;
            }
            if let Some((_, _, cancel)) = active.take() {
                cancel.cancel();
            }
            cancel = vfm_core::GrabCancellation::new();
            *active = Some((media.clone(), time_ms, cancel.clone()));
        }
        let this = self.clone();
        let worker_cancel = cancel.clone();
        std::thread::Builder::new()
            .name("vfm-seek-thumb".into())
            .spawn(move || {
                let captured = this.capture(&media, time_ms, &worker_cancel);
                {
                    let mut active = this.active.lock().unwrap();
                    if active
                        .as_ref()
                        .is_some_and(|(p, t, _)| *p == media && *t == time_ms)
                    {
                        *active = None;
                    }
                }
                let Some(path) = captured else { return };
                let current = this.current.lock().unwrap().clone();
                on_ui_thread(move || {
                    if current.as_path() != media.as_path() {
                        return;
                    }
                    let Some(u) = ui.upgrade() else { return };
                    // The pointer may have moved to another bucket, or left the bar, while
                    // this frame was being grabbed.
                    if !this.is_still_hovering(&media, time_ms) {
                        return;
                    }
                    if let Some(img) = decode_cached(&path) {
                        u.set_seek_thumbnail(img);
                        u.set_seek_thumbnail_show(true);
                    }
                });
            })
            .ok();
    }

    /// Decode one frame at `time_ms` into the cache. Returns the PNG path on success.
    fn capture(
        &self,
        media: &Path,
        time_ms: i64,
        cancel: &vfm_core::GrabCancellation,
    ) -> Option<PathBuf> {
        if let Some(path) = self.cache.get(media, time_ms) {
            return Some(path);
        }
        // A private instance with audio disabled keeps this player from taking the audio
        // device away from the one the user is watching.
        let instance =
            Instance::with_args(&["--no-audio", "--no-video-title-show", "--no-osd", "--quiet"])
                .ok()?;
        let source = instance.media_from_path(media).ok()?;
        let mut player = source.player().ok()?;
        const W: u32 = 480;
        const H: u32 = 270;
        player
            .enable_video_callbacks(W, H, PixelFormat::Rgba)
            .ok()?;
        player.play().ok()?;
        let bridge = player.frame_bridge()?;

        // Wait for the vout to exist before seeking: libVLC ignores a seek issued before the
        // demuxer has resolved the video track, which would capture the first frame instead.
        let deadline = Instant::now() + Duration::from_secs(6);
        while bridge.decoded() == 0 && Instant::now() < deadline && !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(20));
        }
        if cancel.is_cancelled() || bridge.decoded() == 0 {
            player.stop();
            return None;
        }
        let target = time_ms.max(0);
        player.set_time_ms(target);
        // libVLC reports the requested time as soon as the seek is issued, while the vout can
        // still deliver a frame decoded before it. Wait for the clock to reach the target, let
        // the pipeline flush, and only then take a *newly* decoded frame. Without this every
        // thumbnail is the first frame of the file.
        let deadline = Instant::now() + Duration::from_secs(6);
        while target > 0
            && player.time_ms() < target - 1
            && Instant::now() < deadline
            && !cancel.is_cancelled()
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(200));
        let before = bridge.decoded();
        let deadline = Instant::now() + Duration::from_secs(6);
        while bridge.decoded() == before && Instant::now() < deadline && !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(20));
        }
        if cancel.is_cancelled() {
            player.stop();
            return None;
        }
        let mut rgba = vec![0u8; (W * H * 4) as usize];
        let mut captured = false;
        bridge.with_front(|src| {
            rgba.copy_from_slice(src);
            captured = true;
        });
        player.stop();
        if !captured {
            return None;
        }
        let png = vfm_core::encode_rgba_png(W, H, &rgba).ok()?;
        std::fs::create_dir_all(self.cache.root()).ok()?;
        let path = self.cache.path_for(media, time_ms);
        std::fs::write(&path, png).ok()?;
        self.cache.put(media, time_ms, path.clone());
        Some(path)
    }
}
