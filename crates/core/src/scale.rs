//! Display-side resampling for the video surface.
//!
//! Why this exists: the frame arrives at the decoder's native size and the UI
//! has to present it in a window of a different size. Letting the renderer do
//! that has two problems on this build. Slint's software renderer quantises its
//! texture step to 8 fraction bits with truncation (`scene.rs`:
//! `Fixed::<i32,8>::from_fraction(1280, 1920)` keeps 170/256 instead of 2/3),
//! so it draws 1280x720 at 1.5059x rather than 1.5x, never samples the last
//! ~5 source columns, and can only take a single nearest tap. Resampling here,
//! to the exact target size, makes the final blit 1:1 and makes the filter a
//! choice instead of a property of the renderer.
//!
//! The engine is `fast_image_resize`: SIMD convolution (SSE4.1/AVX2) with the
//! kernel support widened on downscales, so a reduction averages instead of
//! dropping pixels. A 1080p -> 900p Catmull-Rom pass costs single-digit
//! milliseconds; a scalar implementation of the same kernel took hundreds.
//!
//! Scope: pixels only. The caller hands over RGBA that has already been decoded
//! and converted; BT.709/BT.601 selection, range handling, subtitle rendering
//! and the decoder are untouched. Nothing here sharpens: the image is
//! reconstructed with a known kernel and nothing else.

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Nearest neighbour: the renderer's current behaviour, kept for comparison.
    Point,
    /// Triangle filter, one source pixel of support each side.
    Bilinear,
    /// Catmull-Rom cubic (a = -0.5): sharper than bilinear, mild ringing.
    Bicubic,
    /// Lanczos with a = 3: the sharpest of the four, rings if unclamped.
    Lanczos3,
}

impl Filter {
    /// Every filter, in increasing order of cost, for CLI parsing and reports.
    pub const ALL: [Filter; 4] = [
        Filter::Point,
        Filter::Bilinear,
        Filter::Bicubic,
        Filter::Lanczos3,
    ];

    /// Stable name used by `--scaler` and by the measurements.
    pub fn name(self) -> &'static str {
        match self {
            Filter::Point => "point",
            Filter::Bilinear => "bilinear",
            Filter::Bicubic => "bicubic",
            Filter::Lanczos3 => "lanczos3",
        }
    }

    /// Parse a user-facing name. Unknown names return `None` so the caller can
    /// report the accepted set instead of silently falling back.
    pub fn parse(name: &str) -> Option<Filter> {
        match name.trim().to_ascii_lowercase().as_str() {
            "point" | "nearest" => Some(Filter::Point),
            "bilinear" | "linear" => Some(Filter::Bilinear),
            "bicubic" | "catmull-rom" => Some(Filter::Bicubic),
            "lanczos3" | "lanczos" => Some(Filter::Lanczos3),
            _ => None,
        }
    }
}

/// Map the public filter choice to the SIMD engine's algorithm.
fn algorithm(filter: Filter) -> ResizeAlg {
    match filter {
        Filter::Point => ResizeAlg::Nearest,
        Filter::Bilinear => ResizeAlg::Convolution(FilterType::Bilinear),
        Filter::Bicubic => ResizeAlg::Convolution(FilterType::CatmullRom),
        Filter::Lanczos3 => ResizeAlg::Convolution(FilterType::Lanczos3),
    }
}

/// An axis-aligned pixel rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Aspect-preserving fit of `src` inside `dst` (CSS `object-fit: contain`),
/// centred, as whole destination pixels. Never crops the source and never
/// stretches it; the remainder becomes background bars.
pub fn fit_contain(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Rect {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Rect {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        };
    }
    let scale = (dst_w as f64 / src_w as f64).min(dst_h as f64 / src_h as f64);
    let w = ((src_w as f64 * scale).round() as u32).clamp(1, dst_w);
    let h = ((src_h as f64 * scale).round() as u32).clamp(1, dst_h);
    Rect {
        x: (dst_w - w) / 2,
        y: (dst_h - h) / 2,
        w,
        h,
    }
}

/// A resampler bound to one source size, one target size and one filter.
///
/// Holds the SIMD engine and the scratch buffer, so a caller that presents a
/// stream reuses both instead of allocating per frame.
pub struct Scaler {
    filter: Filter,
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    content: Rect,
    engine: Resizer,
    options: ResizeOptions,
    /// Holds the resized picture when the target has letterbox/pillarbox bars.
    /// Empty when the content fills the destination exactly.
    scratch: Vec<u8>,
}

impl Scaler {
    /// Build a scaler for `src` -> `dst`.
    ///
    /// `clamp_ringing` is accepted for source compatibility. The SIMD engine
    /// applies the chosen kernel as-is; it does not clamp the negative lobes of
    /// bicubic/Lanczos3, so the caller's flag cannot alter the picture.
    pub fn new(
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
        filter: Filter,
        _clamp_ringing: bool,
    ) -> Option<Scaler> {
        if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
            return None;
        }
        let content = fit_contain(src_w, src_h, dst_w, dst_h);
        let full = Rect {
            x: 0,
            y: 0,
            w: dst_w,
            h: dst_h,
        };
        let scratch = if content == full {
            Vec::new()
        } else {
            vec![0u8; content.w as usize * content.h as usize * 4]
        };
        Some(Scaler {
            filter,
            src_w,
            src_h,
            dst_w,
            dst_h,
            content,
            engine: Resizer::new(),
            // Frames are opaque RGBA; skipping alpha premultiplication avoids an
            // extra full-frame pass per presented image.
            options: ResizeOptions::new()
                .use_alpha(false)
                .resize_alg(algorithm(filter)),
            scratch,
        })
    }

    pub fn filter(&self) -> Filter {
        self.filter
    }

    /// The area inside the destination that holds the image; the rest is bars.
    pub fn content(&self) -> Rect {
        self.content
    }

    pub fn source_size(&self) -> (u32, u32) {
        (self.src_w, self.src_h)
    }

    pub fn destination_size(&self) -> (u32, u32) {
        (self.dst_w, self.dst_h)
    }

    /// True when this scaler is a pure 1:1 copy of the source.
    pub fn is_identity(&self) -> bool {
        self.src_w == self.dst_w
            && self.src_h == self.dst_h
            && self.content
                == Rect {
                    x: 0,
                    y: 0,
                    w: self.dst_w,
                    h: self.dst_h,
                }
    }

    /// Resample `src` (RGBA, `src_w * src_h * 4` bytes) into `dst` (RGBA,
    /// `dst_w * dst_h * 4` bytes). The source buffer is never modified.
    pub fn scale(&mut self, src: &[u8], dst: &mut [u8]) {
        let src_len = self.src_w as usize * self.src_h as usize * 4;
        let dst_len = self.dst_w as usize * self.dst_h as usize * 4;
        assert_eq!(
            src.len(),
            src_len,
            "source buffer does not match the scaler"
        );
        assert_eq!(
            dst.len(),
            dst_len,
            "destination buffer does not match the scaler"
        );
        let full = self.content
            == Rect {
                x: 0,
                y: 0,
                w: self.dst_w,
                h: self.dst_h,
            };
        if full && self.src_w == self.dst_w && self.src_h == self.dst_h {
            dst.copy_from_slice(src);
            return;
        }
        self.fill_bars(dst);
        let src_image = ImageRef::new(self.src_w, self.src_h, src, PixelType::U8x4)
            .expect("the source frame is RGBA8");
        if full {
            let mut dst_image = Image::from_slice_u8(self.dst_w, self.dst_h, dst, PixelType::U8x4)
                .expect("the destination frame is RGBA8");
            self.engine
                .resize(&src_image, &mut dst_image, &self.options)
                .expect("the frame was resized");
            return;
        }
        let content = self.content;
        {
            let mut content_image =
                Image::from_slice_u8(content.w, content.h, &mut self.scratch, PixelType::U8x4)
                    .expect("the scratch frame is RGBA8");
            self.engine
                .resize(&src_image, &mut content_image, &self.options)
                .expect("the frame was resized");
        }
        let dst_stride = self.dst_w as usize * 4;
        let row_len = content.w as usize * 4;
        for row in 0..content.h as usize {
            let dst_off = (content.y as usize + row) * dst_stride + content.x as usize * 4;
            let src_off = row * row_len;
            dst[dst_off..dst_off + row_len]
                .copy_from_slice(&self.scratch[src_off..src_off + row_len]);
        }
    }

    /// Paint everything outside the image area opaque black, so the picture that
    /// lands in dst is the same rectangle the renderer's contain fit would have
    /// produced. Zero work when the aspect matches exactly (the usual case).
    fn fill_bars(&self, dst: &mut [u8]) {
        let stride = self.dst_w as usize * 4;
        let c = self.content;
        let black = |slice: &mut [u8]| {
            for px in slice.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[0, 0, 0, 255]);
            }
        };
        for row in 0..c.y as usize {
            black(&mut dst[row * stride..(row + 1) * stride]);
        }
        for row in (c.y + c.h) as usize..self.dst_h as usize {
            black(&mut dst[row * stride..(row + 1) * stride]);
        }
        let left = c.x as usize * 4;
        let right = (c.x + c.w) as usize * 4;
        for row in c.y as usize..(c.y + c.h) as usize {
            let base = row * stride;
            black(&mut dst[base..base + left]);
            black(&mut dst[base + right..base + stride]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut v = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&f(x, y));
            }
        }
        v
    }

    fn scaled(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32, f: Filter, clamp: bool) -> Vec<u8> {
        let mut s = Scaler::new(sw, sh, dw, dh, f, clamp).unwrap();
        let mut out = vec![0u8; dw as usize * dh as usize * 4];
        s.scale(src, &mut out);
        out
    }

    #[test]
    fn fit_contain_fills_exact_aspect() {
        assert_eq!(
            fit_contain(1280, 720, 1920, 1080),
            Rect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080
            }
        );
        assert_eq!(
            fit_contain(1920, 1080, 1920, 1080),
            Rect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080
            }
        );
    }

    #[test]
    fn fit_contain_pillarboxes_and_letterboxes() {
        let r = fit_contain(1280, 720, 1080, 1080);
        assert_eq!(r.w, 1080);
        assert!(r.h == 607 || r.h == 608, "h = {}", r.h);
        assert_eq!(r.x, 0);
        assert_eq!(r.y, (1080 - r.h) / 2);
        let r = fit_contain(1920, 800, 1280, 720);
        assert_eq!(r.w, 1280);
        assert_eq!(r.h, 533);
        assert_eq!(r.y, 93);
    }

    #[test]
    fn fit_contain_degenerate_sizes_are_empty() {
        assert_eq!(
            fit_contain(0, 720, 1920, 1080),
            Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 0
            }
        );
        assert_eq!(
            fit_contain(1280, 0, 1920, 1080),
            Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 0
            }
        );
    }

    #[test]
    fn identity_is_byte_exact_for_every_filter() {
        let src = frame(37, 23, |x, y| {
            [(x * 7) as u8, (y * 11) as u8, (x + y) as u8, 255]
        });
        for f in Filter::ALL {
            let out = scaled(&src, 37, 23, 37, 23, f, true);
            assert_eq!(out, src, "filter {} changed a 1:1 frame", f.name());
        }
    }

    #[test]
    fn point_doubling_replicates_each_source_pixel() {
        let src = frame(2, 2, |x, y| [(x * 100) as u8, (y * 100) as u8, 10, 255]);
        let out = scaled(&src, 2, 2, 4, 4, Filter::Point, false);
        let px = |x: u32, y: u32| {
            let i = (y as usize * 4 + x as usize) * 4;
            [out[i], out[i + 1], out[i + 2], out[i + 3]]
        };
        for by in 0..2u32 {
            for bx in 0..2u32 {
                let want = [(bx * 100) as u8, (by * 100) as u8, 10, 255];
                for dy in 0..2u32 {
                    for dx in 0..2u32 {
                        assert_eq!(px(bx * 2 + dx, by * 2 + dy), want);
                    }
                }
            }
        }
    }

    #[test]
    fn flat_field_stays_flat_for_every_filter() {
        let src = frame(127, 71, |_, _| [90, 140, 200, 255]);
        for f in Filter::ALL {
            let mut s = Scaler::new(127, 71, 300, 200, f, true).unwrap();
            let content = s.content();
            let mut out = vec![0u8; 300 * 200 * 4];
            s.scale(&src, &mut out);
            for y in content.y..content.y + content.h {
                for x in content.x..content.x + content.w {
                    let i = (y as usize * 300 + x as usize) * 4;
                    assert_eq!(
                        &out[i..i + 4],
                        [90, 140, 200, 255],
                        "filter {} rippled a flat field at {x},{y}",
                        f.name()
                    );
                }
            }
        }
    }

    #[test]
    fn clamp_flag_is_a_no_op_for_the_simd_engine() {
        let src = frame(32, 8, |x, y| [((x * 5 + y * 3) % 256) as u8, 0, 0, 255]);
        for f in Filter::ALL {
            let a = scaled(&src, 32, 8, 80, 20, f, false);
            let b = scaled(&src, 32, 8, 80, 20, f, true);
            assert_eq!(
                a,
                b,
                "filter {} changed when clamping was requested",
                f.name()
            );
        }
    }

    #[test]
    fn channels_are_independent() {
        let src = frame(9, 5, |x, _| [(x * 20) as u8, 0, 0, 255]);
        let out = scaled(&src, 9, 5, 27, 15, Filter::Lanczos3, true);
        for px in out.as_chunks::<4>().0 {
            assert_eq!(px[1], 0);
            assert_eq!(px[2], 0);
        }
    }

    #[test]
    fn bars_are_opaque_black_and_do_not_cover_the_image() {
        let src = frame(1280, 720, |x, y| {
            [(x % 251) as u8, (y % 241) as u8, 90, 255]
        });
        let mut s = Scaler::new(1280, 720, 1080, 1080, Filter::Bilinear, false).unwrap();
        let content = s.content();
        let mut out = vec![0u8; 1080 * 1080 * 4];
        s.scale(&src, &mut out);
        let px = |x: u32, y: u32| {
            let i = (y as usize * 1080 + x as usize) * 4;
            [out[i], out[i + 1], out[i + 2], out[i + 3]]
        };
        for y in 0..content.y {
            assert_eq!(px(0, y), [0, 0, 0, 255]);
            assert_eq!(px(1079, y), [0, 0, 0, 255]);
        }
        assert_ne!(px(540, content.y + content.h / 2), [0, 0, 0, 255]);
    }

    #[test]
    fn source_frame_is_never_modified() {
        let src = frame(64, 36, |x, y| [(x * 3) as u8, (y * 5) as u8, 7, 255]);
        let before = src.clone();
        let _ = scaled(&src, 64, 36, 150, 90, Filter::Lanczos3, true);
        assert_eq!(src, before);
    }

    #[test]
    fn downscale_averages_a_checkerboard() {
        let src = frame(4, 4, |x, y| {
            let v = if (x + y) % 2 == 0 { 255 } else { 0 };
            [v, v, v, 255]
        });
        let out = scaled(&src, 4, 4, 2, 2, Filter::Bilinear, false);
        for px in out.as_chunks::<4>().0 {
            assert!((110..=145).contains(&px[0]), "averaged to {}", px[0]);
        }
    }

    #[test]
    fn downscale_keeps_an_isolated_pixel_visible() {
        let mut src = frame(16, 16, |_, _| [0, 0, 0, 255]);
        let i = (8 * 16 + 8) * 4;
        src[i..i + 3].copy_from_slice(&[255, 255, 255]);
        let out = scaled(&src, 16, 16, 4, 4, Filter::Bilinear, false);
        assert!(
            out.as_chunks::<4>().0.iter().any(|px| px[0] > 0),
            "the downscale dropped an isolated bright pixel"
        );
    }

    #[test]
    fn identity_scaler_reports_identity() {
        let s = Scaler::new(1920, 1080, 1920, 1080, Filter::Lanczos3, true).unwrap();
        assert!(s.is_identity());
        let s = Scaler::new(1280, 720, 1920, 1080, Filter::Lanczos3, true).unwrap();
        assert!(!s.is_identity());
    }

    #[test]
    fn zero_sizes_are_rejected() {
        assert!(Scaler::new(0, 720, 1920, 1080, Filter::Point, false).is_none());
        assert!(Scaler::new(1280, 720, 0, 1080, Filter::Bilinear, false).is_none());
    }

    #[test]
    #[should_panic(expected = "destination buffer does not match")]
    fn mismatched_destination_is_rejected() {
        let src = frame(4, 4, |_, _| [0, 0, 0, 255]);
        let mut s = Scaler::new(4, 4, 8, 8, Filter::Point, false).unwrap();
        let mut out = vec![0u8; 8 * 8 * 4 - 4];
        s.scale(&src, &mut out);
    }

    #[test]
    fn filter_names_round_trip() {
        for f in Filter::ALL {
            assert_eq!(Filter::parse(f.name()), Some(f));
        }
        assert_eq!(Filter::parse("LANCZOS3"), Some(Filter::Lanczos3));
        assert_eq!(Filter::parse("nope"), None);
    }
}
