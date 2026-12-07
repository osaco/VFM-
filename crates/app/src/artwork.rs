//! Artwork resolution for library items.
//!
//! Priority order (first hit wins):
//!   1. An explicit sidecar image next to the media file
//!      (`<stem>.jpg|jpeg|png|webp`, or `poster.*` / `folder.*` in the dir).
//!   2. An embedded cover read via `lofty` (audio tags, and video containers
//!      that carry attached pictures).
//!
//! When nothing matches, the caller renders a deliberate neutral empty-art
//! plate — unrelated imagery is never substituted for missing user artwork.
//! The design-reference artwork that used to be matched by filename here was a
//! development fixture and no longer ships in the user path.

use std::path::{Path, PathBuf};

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Extensions treated as image sidecars.
const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp"];
/// Conventional artwork basenames inside a media folder.
const COVER_STEMS: &[&str] = &["poster", "folder", "cover", "artwork", "thumb"];

/// Resolved artwork for one media item.
pub struct Artwork {
    pub image: Image,
    pub has_artwork: bool,
}

impl Artwork {
    fn none() -> Self {
        Self {
            image: Image::default(),
            has_artwork: false,
        }
    }
}

/// Find a sidecar image beside the media file.
fn find_sidecar(media: &Path) -> Option<PathBuf> {
    let dir = media.parent()?;
    let stem = media.file_stem()?.to_string_lossy().to_lowercase();

    // Same-stem image in the same directory.
    for ext in IMAGE_EXT {
        let cand = dir.join(format!("{stem}.{ext}"));
        if cand.is_file() {
            return Some(cand);
        }
    }
    // Conventional cover names.
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut found: Vec<PathBuf> = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            let Some(s) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !COVER_STEMS.iter().any(|c| s.eq_ignore_ascii_case(c)) {
                continue;
            }
            let ok_ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| IMAGE_EXT.iter().any(|e| s.eq_ignore_ascii_case(e)))
                .unwrap_or(false);
            if ok_ext {
                found.push(p);
            }
        }
        found.sort();
        if let Some(p) = found.into_iter().next() {
            return Some(p);
        }
    }
    None
}

fn decode(bytes: &[u8]) -> Option<Image> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > 1024 || img.height() > 1024 {
        img.resize(1024, 1024, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    buf.make_mut_bytes().copy_from_slice(&rgba);
    Some(Image::from_rgba8(buf))
}

/// Read an image file into a Slint image, downscaling very large sources so a
/// 4K poster does not stall the UI thread.
fn load_image_file(path: &Path) -> Option<Image> {
    decode(&std::fs::read(path).ok()?)
}

/// Embedded cover via `player-core` (which owns the `lofty` dependency).
fn embedded_cover(media: &Path) -> Option<Image> {
    decode(&player_core::metadata::extract_cover_bytes(media)?)
}

/// Resolve artwork for one media path. Never invents imagery: if nothing is
/// found the returned `Artwork` reports `has_artwork == false` so the UI can
/// draw its empty-art plate.
pub fn resolve(media: &Path) -> Artwork {
    if let Some(p) = find_sidecar(media)
        && let Some(img) = load_image_file(&p)
    {
        return Artwork {
            image: img,
            has_artwork: true,
        };
    }
    if let Some(img) = embedded_cover(media) {
        return Artwork {
            image: img,
            has_artwork: true,
        };
    }
    Artwork::none()
}
