//! Seek-bar hover thumbnail cache. Pure cache/timing logic; the actual frame grab is done by
//! a headless libVLC player in the app layer. Caching and cancellation live here so they are
//! unit-testable and shared with the phase-4 thumbnail cache conventions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Encode a decoded RGBA8 frame as a PNG for the seek-thumbnail cache.
///
/// The thumbnail is written by the app's headless grabber, which receives raw pixels from
/// libVLC's video callbacks. Encoding here keeps the file format in one unit-tested place and
/// avoids a dependency on a system image encoder in the shipped bundle.
pub fn encode_rgba_png(
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
    }
    Ok(bytes)
}

/// Bucket a hover position into a time key so nearby hovers reuse one frame.
///
/// The returned time is the *centre* of the bucket, not its start, so the grabbed frame is
/// never more than half a bucket away from the timecode the preview card prints next to it.
pub fn bucket_position(position: f32, duration_ms: i64, buckets: u32) -> i64 {
    if duration_ms <= 0 || buckets == 0 {
        return 0;
    }
    let buckets = buckets as f64;
    let p = (position as f64).clamp(0.0, 1.0);
    let index = (p * buckets).floor().clamp(0.0, buckets - 1.0);
    let centre = (index + 0.5) * (duration_ms as f64 / buckets);
    (centre.round() as i64).clamp(0, duration_ms - 1)
}

/// Bounded FIFO/LRU-ish cache of grabbed thumbnail files keyed by (media path, time bucket).
#[derive(Debug, Clone)]
pub struct SeekThumbnailCache {
    root: PathBuf,
    capacity: usize,
    order: Arc<std::sync::Mutex<Vec<(PathBuf, i64)>>>,
    map: Arc<std::sync::Mutex<HashMap<(PathBuf, i64), PathBuf>>>,
}

impl SeekThumbnailCache {
    pub fn new(root: impl Into<PathBuf>, capacity: usize) -> Self {
        Self {
            root: root.into(),
            capacity: capacity.max(1),
            order: Arc::new(std::sync::Mutex::new(Vec::new())),
            map: Arc::new(std::sync::Mutex::new(HashMap::new())),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path_for(&self, media: &Path, time_ms: i64) -> PathBuf {
        let name = format!(
            "{}-{}.png",
            crate::library::ThumbnailCache::key_for(media).trim_end_matches(".png"),
            time_ms
        );
        self.root.join(name)
    }

    pub fn get(&self, media: &Path, time_ms: i64) -> Option<PathBuf> {
        let key = (media.to_path_buf(), time_ms);
        let map = self.map.lock().unwrap();
        let path = map.get(&key).cloned();
        if path.is_some() {
            // Move to the back (most recently used).
            let mut order = self.order.lock().unwrap();
            if let Some(i) = order.iter().position(|k| *k == key) {
                let entry = order.remove(i);
                order.push(entry);
            }
        }
        path.filter(|p| p.is_file())
    }

    /// Register a captured file. Evicts the oldest entry beyond capacity.
    pub fn put(&self, media: &Path, time_ms: i64, path: PathBuf) {
        let key = (media.to_path_buf(), time_ms);
        {
            let mut map = self.map.lock().unwrap();
            map.insert(key.clone(), path);
        }
        let mut order = self.order.lock().unwrap();
        order.retain(|k| *k != key);
        order.push(key.clone());
        while order.len() > self.capacity {
            let old = order.remove(0);
            if let Some(p) = self.map.lock().unwrap().remove(&old) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.map.lock().unwrap().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&self) {
        self.map.lock().unwrap().clear();
        self.order.lock().unwrap().clear();
    }
}

/// Cancellation token for an in-flight thumbnail grab.
#[derive(Debug, Clone, Default)]
pub struct GrabCancellation(Arc<AtomicBool>);

impl GrabCancellation {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_png_round_trips_the_exact_rgba_pixels() {
        let (w, h) = (3u32, 2u32);
        let src: Vec<u8> = (0..(w * h * 4) as u8).collect();
        let bytes = encode_rgba_png(w, h, &src).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let mut reader = decoder.read_info().unwrap();
        let mut out = vec![0u8; reader.output_buffer_size().expect("RGBA8 buffer size")];
        let info = reader.next_frame(&mut out).unwrap();
        assert_eq!((info.width, info.height), (w, h));
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(&out[..info.buffer_size()], src.as_slice());
    }

    #[test]
    fn buckets_are_bounded_and_repeatable() {
        assert_eq!(bucket_position(0.0, 120_000, 10), 6_000);
        assert_eq!(bucket_position(1.0, 120_000, 10), 114_000);
        assert_eq!(
            bucket_position(0.55, 120_000, 10),
            bucket_position(0.54, 120_000, 10)
        );
        assert_eq!(bucket_position(0.5, 0, 10), 0);
        assert_eq!(bucket_position(0.5, 120_000, 0), 0);
    }

    #[test]
    fn a_bucket_never_points_past_the_end_of_the_media() {
        // 1 ms of media with 32 buckets: integer division used to make every bucket 0.
        assert_eq!(bucket_position(1.0, 1, 32), 0);
        for b in [1u32, 2, 7, 32, 900] {
            let t = bucket_position(1.0, 35_000, b);
            assert!((0..35_000).contains(&t), "bucket {b} -> {t}");
        }
    }

    #[test]
    fn the_bucket_time_stays_within_half_a_bucket_of_the_hover() {
        // The card prints the hover time, so the frame must not be a whole bucket behind it.
        let duration = 35_000i64;
        let buckets = 32u32;
        let half = duration / buckets as i64 / 2 + 1;
        for i in 0..40 {
            let p = i as f32 / 39.0;
            let hover = (p * duration as f32) as i64;
            let bucket = bucket_position(p, duration, buckets);
            assert!(
                (hover - bucket).abs() <= half + 1,
                "p={p} hover={hover} bucket={bucket}"
            );
        }
    }

    #[test]
    fn cache_stores_gets_and_evicts() {
        let dir = std::env::temp_dir().join(format!("vfm-seekcache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cache = SeekThumbnailCache::new(&dir, 2);
        let media = Path::new("show/ep.mkv");
        let a = cache.path_for(media, 1_000);
        let b = cache.path_for(media, 2_000);
        let c = cache.path_for(media, 3_000);
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        std::fs::write(&c, b"c").unwrap();
        cache.put(media, 1_000, a.clone());
        cache.put(media, 2_000, b.clone());
        assert!(cache.get(media, 1_000).is_some());
        cache.put(media, 3_000, c.clone());
        assert_eq!(cache.len(), 2);
        // `a` was touched by get() so it is now MRU; the untouched `b` is evicted.
        assert!(cache.get(media, 1_000).is_some());
        assert!(cache.get(media, 2_000).is_none());
        assert!(cache.get(media, 3_000).is_some());
        cache.clear();
        assert!(cache.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cancellation_is_sticky() {
        let c = GrabCancellation::new();
        assert!(!c.is_cancelled());
        c.cancel();
        assert!(c.is_cancelled());
        c.cancel();
        assert!(c.is_cancelled());
    }
}
