//! Look effects for decoded frames: crop, sharpen, posterize, sepia and film grain.
//!
//! These started as libVLC video-filter options, but a media option never reaches the
//! filter chain libVLC builds in front of the app's callback vout, so the filters applied
//! to nothing. Every frame already passes through this crate for rotation, so the look
//! lives here as well: pure math, no unsafe, and it changes the picture immediately,
//! exactly like the sliders imply.

/// Pixel look applied on top of the decoded frame.
///
/// All strengths are integer percentages so the struct stays `Copy` and cheap to move into
/// the presenter thread. `posterize` is the level count (`0` disables it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VideoLook {
    pub crop_top: u32,
    pub crop_bottom: u32,
    pub crop_left: u32,
    pub crop_right: u32,
    /// 0..=100, unsharp mask strength.
    pub sharpen: u8,
    /// 0 = off, otherwise 2..=32 colour levels per channel.
    pub posterize: u8,
    /// 0..=100, how far the picture is pushed towards the sepia palette.
    pub sepia: u8,
    /// 0..=100, film grain amount.
    pub grain: u8,
}

/// Smallest frame edge the crop may leave behind; below that the picture would vanish.
const MIN_EDGE: u32 = 16;

impl VideoLook {
    /// True when the frame can be passed through untouched.
    pub fn is_identity(&self) -> bool {
        self.crop_top == 0
            && self.crop_bottom == 0
            && self.crop_left == 0
            && self.crop_right == 0
            && self.sharpen == 0
            && self.posterize < 2
            && self.sepia == 0
            && self.grain == 0
    }

    /// Size of the frame after cropping.
    pub fn output_size(&self, width: u32, height: u32) -> (u32, u32) {
        let (left, right) = self.crop_columns(width);
        let (top, bottom) = self.crop_rows(height);
        (width - left - right, height - top - bottom)
    }

    fn crop_columns(&self, width: u32) -> (u32, u32) {
        let left = self.crop_left.min(width.saturating_sub(MIN_EDGE));
        let right = self.crop_right.min(width.saturating_sub(MIN_EDGE) - left);
        (left, right)
    }

    fn crop_rows(&self, height: u32) -> (u32, u32) {
        let top = self.crop_top.min(height.saturating_sub(MIN_EDGE));
        let bottom = self.crop_bottom.min(height.saturating_sub(MIN_EDGE) - top);
        (top, bottom)
    }

    /// Apply the look to an RGBA8 frame.
    ///
    /// Returns `None` when nothing would change. `seed` animates the grain; callers pass a
    /// counter that advances per frame so the noise does not freeze on screen.
    pub fn apply_into(
        &self,
        src: &[u8],
        width: u32,
        height: u32,
        seed: u64,
    ) -> Option<(Vec<u8>, u32, u32)> {
        if self.is_identity() {
            return None;
        }
        debug_assert_eq!(src.len(), (width as usize) * (height as usize) * 4);

        let (left, _right) = self.crop_columns(width);
        let (top, _bottom) = self.crop_rows(height);
        let (out_w, out_h) = self.output_size(width, height);
        if out_w == 0 || out_h == 0 {
            return None;
        }

        // Crop by copying whole rows: the picture keeps its shape, and the stage scales what
        // is left, which is what removing black bars means to a viewer.
        let mut current: Vec<u8> = if left > 0 || top > 0 || out_w != width || out_h != height {
            let stride = (width as usize) * 4;
            let row_bytes = (out_w as usize) * 4;
            let mut buf = vec![0u8; row_bytes * (out_h as usize)];
            for y in 0..out_h as usize {
                let src_start = (y + top as usize) * stride + (left as usize) * 4;
                let dst_start = y * row_bytes;
                buf[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&src[src_start..src_start + row_bytes]);
            }
            buf
        } else {
            src.to_vec()
        };

        if self.sharpen > 0 {
            current = sharpen(&current, out_w, out_h, f32::from(self.sharpen) / 100.0);
        }
        if self.posterize >= 2 || self.sepia > 0 || self.grain > 0 {
            tint(&mut current, self, seed);
        }
        Some((current, out_w, out_h))
    }
}

/// Unsharp mask with a five-point kernel: `out = c + k * (4c - left - right - up - down)`.
fn sharpen(src: &[u8], width: u32, height: u32, strength: f32) -> Vec<u8> {
    let mut dst = src.to_vec();
    let w = width as usize;
    let h = height as usize;
    if w < 3 || h < 3 {
        return dst;
    }
    let stride = w * 4;
    let k = strength.clamp(0.0, 1.0);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * stride + x * 4;
            for c in 0..3 {
                let up = src[i - stride + c] as f32;
                let down = src[i + stride + c] as f32;
                let left = src[i - 4 + c] as f32;
                let right = src[i + 4 + c] as f32;
                let centre = src[i + c] as f32;
                let edge = 4.0 * centre - left - right - up - down;
                dst[i + c] = (centre + k * edge).clamp(0.0, 255.0) as u8;
            }
        }
    }
    dst
}

/// Posterize, sepia and grain in one pass over the pixels.
fn tint(buf: &mut [u8], look: &VideoLook, seed: u64) {
    let levels = look.posterize.clamp(2, 32) as u32;
    let posterize_on = look.posterize >= 2;
    let mut lut = [0u8; 256];
    for (value, slot) in lut.iter_mut().enumerate() {
        let steps = (levels - 1) as f32;
        let quantised = (value as f32 / 255.0 * steps).round() / steps * 255.0;
        *slot = quantised.round().clamp(0.0, 255.0) as u8;
    }
    let sepia = f32::from(look.sepia) / 100.0;
    let grain = f32::from(look.grain) / 100.0;
    let mut noise = seed | 1;
    for pixel in buf.as_chunks_mut::<4>().0 {
        let (mut r, mut g, mut b) = (pixel[0], pixel[1], pixel[2]);
        if posterize_on {
            r = lut[r as usize];
            g = lut[g as usize];
            b = lut[b as usize];
        }
        if sepia > 0.0 {
            let (fr, fg, fb) = (f32::from(r), f32::from(g), f32::from(b));
            let sr = 0.393 * fr + 0.769 * fg + 0.189 * fb;
            let sg = 0.349 * fr + 0.686 * fg + 0.168 * fb;
            let sb = 0.272 * fr + 0.534 * fg + 0.131 * fb;
            r = mix(fr, sr, sepia);
            g = mix(fg, sg, sepia);
            b = mix(fb, sb, sepia);
        }
        if grain > 0.0 {
            // Cheap integer hash: same seed, same noise, so the picture does not crawl when
            // the same frame is uploaded twice.
            noise ^= noise << 13;
            noise ^= noise >> 7;
            noise ^= noise << 17;
            let sample = ((noise >> 24) & 0xFF) as f32;
            let delta = (sample / 255.0 - 0.5) * 96.0 * grain;
            r = (f32::from(r) + delta).clamp(0.0, 255.0) as u8;
            g = (f32::from(g) + delta).clamp(0.0, 255.0) as u8;
            b = (f32::from(b) + delta).clamp(0.0, 255.0) as u8;
        }
        pixel[0] = r;
        pixel[1] = g;
        pixel[2] = b;
    }
}

fn mix(from: f32, to: f32, amount: f32) -> u8 {
    (from + (to - from) * amount).clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, colour: [u8; 4]) -> Vec<u8> {
        colour
            .iter()
            .copied()
            .cycle()
            .take((w * h * 4) as usize)
            .collect()
    }

    #[test]
    fn identity_returns_none() {
        let look = VideoLook::default();
        assert!(look.is_identity());
        assert!(look
            .apply_into(&frame(4, 4, [1, 2, 3, 255]), 4, 4, 7)
            .is_none());
    }

    #[test]
    fn crop_shrinks_the_frame_without_touching_colour() {
        let look = VideoLook {
            crop_top: 4,
            crop_bottom: 2,
            crop_left: 3,
            crop_right: 1,
            ..VideoLook::default()
        };
        assert_eq!(look.output_size(64, 36), (60, 30));
        let (out, w, h) = look
            .apply_into(&frame(64, 36, [10, 20, 30, 255]), 64, 36, 0)
            .expect("crop changes the frame");
        assert_eq!((w, h), (60, 30));
        assert_eq!(out.len(), 60 * 30 * 4);
        assert_eq!(&out[..4], &[10, 20, 30, 255]);
    }

    #[test]
    fn crop_never_removes_every_row_or_column() {
        let look = VideoLook {
            crop_left: 4000,
            crop_right: 4000,
            ..VideoLook::default()
        };
        let (w, h) = look.output_size(1280, 720);
        assert_eq!(w, MIN_EDGE);
        assert_eq!(h, 720);
    }

    #[test]
    fn full_sepia_turns_red_into_a_warm_brown() {
        let look = VideoLook {
            sepia: 100,
            ..VideoLook::default()
        };
        let (out, _, _) = look
            .apply_into(&frame(2, 2, [255, 0, 0, 255]), 2, 2, 3)
            .expect("sepia changes the frame");
        let (r, g, b) = (out[0], out[1], out[2]);
        assert!(r > g && g > b, "red should stay warm: {r} {g} {b}");
        assert!(g > 60, "the green channel rises in sepia: {g}");
    }

    #[test]
    fn posterize_two_levels_snaps_to_black_or_white() {
        let look = VideoLook {
            posterize: 2,
            ..VideoLook::default()
        };
        let (out, _, _) = look
            .apply_into(&frame(1, 1, [40, 200, 130, 255]), 1, 1, 0)
            .expect("posterize changes the frame");
        assert_eq!(out[0], 0);
        assert_eq!(out[1], 255);
        assert_eq!(out[2], 255);
    }

    #[test]
    fn grain_is_deterministic_for_a_seed_and_moves_between_frames() {
        let look = VideoLook {
            grain: 100,
            ..VideoLook::default()
        };
        let src = frame(8, 8, [128, 128, 128, 255]);
        let a = look.apply_into(&src, 8, 8, 11).unwrap().0;
        let b = look.apply_into(&src, 8, 8, 11).unwrap().0;
        let c = look.apply_into(&src, 8, 8, 12).unwrap().0;
        assert_eq!(a, b, "the same frame must not flicker");
        assert_ne!(a, c, "the next frame needs fresh noise");
    }

    #[test]
    fn sharpen_keeps_flat_areas_flat() {
        let look = VideoLook {
            sharpen: 100,
            ..VideoLook::default()
        };
        let (out, _, _) = look
            .apply_into(&frame(16, 16, [90, 90, 90, 255]), 16, 16, 0)
            .expect("sharpen changes the frame");
        assert!(out
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[..3] == [90, 90, 90]));
    }
}
