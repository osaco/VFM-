//! Finishing a snapshot: libVLC only ever writes PNG, so JPEG is done here.
//!
//! `libvlc_video_take_snapshot` with an explicit file name ignores `--snapshot-format` and
//! `:snapshot-format=` and writes PNG regardless (measured against the vendored 3.0 runtime:
//! both produced PNG magic bytes in a file named `.jpg`). So the app asks libVLC for a scratch
//! PNG and this module turns it into the file the user's settings describe.
//!
//! The rule that keeps this honest: a snapshot is never lost to a conversion failure. If the
//! JPEG path fails for any reason, the PNG is kept under its own name and the caller is told
//! which file actually exists.

use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Quality for the JPEG path. VLC's default snapshot quality is 75; 90 keeps a still frame
/// from looking soft when the user zooms into it afterwards.
pub const JPEG_QUALITY: u8 = 90;

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("snapshot file could not be read: {0}")]
    Read(String),
    #[error("snapshot could not be decoded: {0}")]
    Decode(String),
    #[error("snapshot could not be encoded: {0}")]
    Encode(String),
    #[error("snapshot could not be written: {0}")]
    Write(String),
}

/// True when the path asks for JPEG by extension.
pub fn is_jpeg(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()),
        Some(ext) if ext == "jpg" || ext == "jpeg"
    )
}

/// Turn the scratch PNG libVLC wrote into the final file, and report what was written.
///
/// PNG is a rename. JPEG decodes, re-encodes, then removes the scratch file. On any failure in
/// the JPEG path the scratch PNG is kept (renamed to a `.png` sibling of `final_path`) rather
/// than deleted, so the user still has the frame they asked for.
pub fn finish_snapshot(temp: &Path, final_path: &Path) -> Result<PathBuf, SnapshotError> {
    let bytes = std::fs::read(temp).map_err(|e| SnapshotError::Read(e.to_string()))?;
    if !is_jpeg(final_path) {
        std::fs::rename(temp, final_path).map_err(|e| SnapshotError::Write(e.to_string()))?;
        return Ok(final_path.to_path_buf());
    }
    match transcode_png_to_jpeg(&bytes, JPEG_QUALITY) {
        Ok(jpeg) => {
            if let Some(dir) = final_path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            std::fs::write(final_path, jpeg).map_err(|e| SnapshotError::Write(e.to_string()))?;
            // The scratch file has served its purpose; a leftover would clutter the folder.
            let _ = std::fs::remove_file(temp);
            Ok(final_path.to_path_buf())
        }
        Err(e) => {
            let mut fallback = final_path.to_path_buf();
            fallback.set_extension("png");
            std::fs::rename(temp, &fallback).map_err(|_| e)?;
            Ok(fallback)
        }
    }
}

/// Decode an 8-bit PNG and encode it as baseline JPEG, dropping any alpha channel.
pub fn transcode_png_to_jpeg(png_bytes: &[u8], quality: u8) -> Result<Vec<u8>, SnapshotError> {
    let mut out: Vec<u8> = Vec::new();
    let (width, height, rgb) = decode_png_rgba8(png_bytes)?;
    let writer = Cursor::new(&mut out);
    let encoder = jpeg_encoder::Encoder::new(writer, quality);
    encoder
        .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| SnapshotError::Encode(e.to_string()))?;
    Ok(out)
}

/// Decode a PNG to plain RGB bytes. Returns `(width, height, rgb)`.
fn decode_png_rgba8(bytes: &[u8]) -> Result<(u16, u16, Vec<u8>), SnapshotError> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(|e| SnapshotError::Decode(e.to_string()))?;
    let bit_depth = reader.info().bit_depth;
    if bit_depth != png::BitDepth::Eight {
        return Err(SnapshotError::Decode(format!(
            "only 8-bit PNG snapshots are supported, not {bit_depth:?}"
        )));
    }
    let mut buffer = vec![
        0u8;
        reader
            .output_buffer_size()
            .ok_or_else(|| SnapshotError::Decode("unknown output size".into()))?
    ];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|e| SnapshotError::Decode(e.to_string()))?;
    let width = u16::try_from(frame.width)
        .map_err(|_| SnapshotError::Decode("frame wider than 65535 px".into()))?;
    let height = u16::try_from(frame.height)
        .map_err(|_| SnapshotError::Decode("frame taller than 65535 px".into()))?;
    let pixels: usize = width as usize * height as usize;
    let mut rgb = Vec::with_capacity(pixels * 3);
    match frame.color_type {
        png::ColorType::Rgba => {
            for px in buffer[..pixels * 4].as_chunks::<4>().0 {
                rgb.extend_from_slice(&px[..3]);
            }
        }
        png::ColorType::Rgb => {
            for px in buffer[..pixels * 3].as_chunks::<3>().0 {
                rgb.extend_from_slice(px);
            }
        }
        png::ColorType::Grayscale => {
            for &g in &buffer[..pixels] {
                rgb.extend_from_slice(&[g, g, g]);
            }
        }
        other => return Err(SnapshotError::Decode(format!("colour type {other:?}"))),
    }
    Ok((width, height, rgb))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny PNG the way libVLC writes one: 8-bit RGBA, unfiltered pixel data.
    fn sample_png(width: u32, height: u32) -> Vec<u8> {
        let mut raw = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                raw.extend_from_slice(&[(x * 8) as u8, (y * 8) as u8, 128, 255]);
            }
        }
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(Cursor::new(&mut out), width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&raw).unwrap();
        }
        out
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vfm-snap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn transcode_produces_jpeg_magic_bytes() {
        let png = sample_png(16, 12);
        let jpeg = transcode_png_to_jpeg(&png, JPEG_QUALITY).unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8]), "not a JPEG stream");
        assert!(jpeg.ends_with(&[0xFF, 0xD9]), "JPEG stream not finalised");
        assert!(jpeg.len() > 100);
    }

    #[test]
    fn png_target_is_a_rename_and_keeps_bytes() {
        let temp = temp_path("a-temp.png");
        let final_path = temp_path("a-0001.png");
        let _ = std::fs::remove_file(&final_path);
        std::fs::write(&temp, b"fake png bytes").unwrap();
        let written = finish_snapshot(&temp, &final_path).unwrap();
        assert_eq!(written, final_path);
        assert_eq!(std::fs::read(&final_path).unwrap(), b"fake png bytes");
        assert!(
            !temp.exists(),
            "scratch file should be gone after the rename"
        );
    }

    #[test]
    fn jpeg_target_is_transcoded_and_scratch_removed() {
        let temp = temp_path("b-temp.png");
        let final_path = temp_path("b-0001.jpg");
        let _ = std::fs::remove_file(&final_path);
        std::fs::write(&temp, sample_png(16, 12)).unwrap();
        let written = finish_snapshot(&temp, &final_path).unwrap();
        assert_eq!(written, final_path);
        let bytes = std::fs::read(&final_path).unwrap();
        assert!(bytes.starts_with(&[0xFF, 0xD8]));
        assert!(!temp.exists());
    }

    #[test]
    fn a_broken_jpeg_conversion_still_keeps_the_frame_as_png() {
        let temp = temp_path("c-temp.png");
        let final_path = temp_path("c-0001.jpg");
        let png_fallback = temp_path("c-0001.png");
        let _ = std::fs::remove_file(&final_path);
        let _ = std::fs::remove_file(&png_fallback);
        // Not a PNG at all: the transcode must fail, and the user must still get a file.
        std::fs::write(&temp, b"definitely not a png").unwrap();
        let written = finish_snapshot(&temp, &final_path).unwrap();
        assert_eq!(written, png_fallback);
        assert_eq!(
            std::fs::read(&png_fallback).unwrap(),
            b"definitely not a png"
        );
        assert!(!final_path.exists());
    }

    #[test]
    fn is_jpeg_accepts_both_extensions_case_insensitively() {
        assert!(is_jpeg(Path::new("D:/x/a.jpg")));
        assert!(is_jpeg(Path::new("D:/x/a.JPEG")));
        assert!(!is_jpeg(Path::new("D:/x/a.png")));
        assert!(!is_jpeg(Path::new("D:/x/a")));
    }

    #[test]
    fn missing_scratch_file_is_reported_not_panicked() {
        let err =
            finish_snapshot(&temp_path("does-not-exist.png"), &temp_path("z.png")).unwrap_err();
        assert!(matches!(err, SnapshotError::Read(_)));
    }
}
