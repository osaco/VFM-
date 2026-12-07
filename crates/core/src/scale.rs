//! Display-side resampling for the video surface (experimental, opt-in).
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
//! Scope: pixels only. The caller hands over RGBA that has already been decoded
//! and converted; BT.709/BT.601 selection, range handling, subtitle rendering
//! and the decoder are untouched. Nothing here sharpens: the image is
//! reconstructed with a known kernel and nothing else.
//!
//! The filter is separable: one horizontal pass into a floating-point scratch
//! buffer, then one vertical pass into the destination. That is one
//! intermediate buffer per frame, owned and reused by the [`Scaler`], plus the
//! destination itself.

/// How output pixels are reconstructed from source pixels.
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

    /// Kernel radius in source pixels at 1:1 scale.
    fn radius(self) -> f32 {
        match self {
            Filter::Point => 0.5,
            Filter::Bilinear => 1.0,
            Filter::Bicubic => 2.0,
            Filter::Lanczos3 => 3.0,
        }
    }

    /// Kernel value at distance `x`, in source pixels.
    fn kernel(self, x: f32) -> f32 {
        let x = x.abs();
        match self {
            Filter::Point => {
                if x < 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            Filter::Bilinear => {
                if x < 1.0 {
                    1.0 - x
                } else {
                    0.0
                }
            }
            Filter::Bicubic => {
                if x < 1.0 {
                    1.5 * x * x * x - 2.5 * x * x + 1.0
                } else if x < 2.0 {
                    -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0
                } else {
                    0.0
                }
            }
            Filter::Lanczos3 => {
                if x < 3.0 {
                    sinc(x) * sinc(x / 3.0)
                } else {
                    0.0
                }
            }
        }
    }

    /// True when the kernel has negative lobes, i.e. when it can overshoot a
    /// step edge and ring around bright text.
    fn has_negative_lobes(self) -> bool {
        matches!(self, Filter::Bicubic | Filter::Lanczos3)
    }
}

fn sinc(x: f32) -> f32 {
    if x.abs() < 1e-6 {
        1.0
    } else {
        let p = core::f32::consts::PI * x;
        p.sin() / p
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

/// One axis of the separable filter: for every destination index, which source
/// pixels contribute and with what weight.
#[derive(Clone, Debug)]
struct Axis {
    /// First source index each destination pixel reads.
    starts: Vec<u32>,
    /// Taps per destination pixel (1 for point).
    counts: Vec<u8>,
    /// Where each destination pixel's weights begin in `weights`.
    offsets: Vec<u32>,
    /// Normalised weights, concatenated.
    weights: Vec<f32>,
}
impl Axis {
    fn taps(&self, i: usize) -> (u32, &[f32]) {
        let start = self.offsets[i] as usize;
        let count = self.counts[i] as usize;
        (self.starts[i], &self.weights[start..start + count])
    }

    /// Build the taps for one axis. `filter_scale` widens the kernel when the
    /// image is being reduced, so a downscale averages instead of dropping
    /// pixels; upscales use the kernel at its natural width.
    fn build(src_n: u32, dst_n: u32, filter: Filter) -> Axis {
        let scale = dst_n as f32 / src_n as f32;
        let inv = 1.0 / scale;
        let filter_scale = scale.min(1.0);
        let max_src = src_n as f32 - 1.0;
        let mut starts = Vec::with_capacity(dst_n as usize);
        let mut counts = Vec::with_capacity(dst_n as usize);
        let mut offsets = Vec::with_capacity(dst_n as usize);
        let mut weights: Vec<f32> = Vec::with_capacity(dst_n as usize * 8);
        for o in 0..dst_n {
            // Centre of the destination pixel, expressed in source pixels.
            let center = (o as f32 + 0.5) * inv - 0.5;
            if filter == Filter::Point {
                let i = center.round().clamp(0.0, max_src) as u32;
                starts.push(i);
                counts.push(1);
                offsets.push(weights.len() as u32);
                weights.push(1.0);
                continue;
            }
            let radius = filter.radius() / filter_scale;
            let lo = (center - radius).floor() as i32;
            let hi = (center + radius).ceil() as i32;
            let start = lo.clamp(0, max_src as i32) as u32;
            let end = hi.clamp(0, max_src as i32) as u32;
            let n = (end - start + 1) as usize;
            let weight_offset = weights.len() as u32;
            weights.resize(weights.len() + n, 0.0);
            let mut sum = 0.0f32;
            for i in lo..=hi {
                let idx = i.clamp(0, max_src as i32) as u32;
                let w = filter.kernel((center - i as f32) * filter_scale);
                weights[weight_offset as usize + (idx - start) as usize] += w;
                sum += w;
            }
            // Normalise so a flat field stays exactly flat. A zero sum can only
            // happen for a degenerate kernel; fall back to the nearest tap.
            if sum.abs() > f32::EPSILON {
                for w in &mut weights[weight_offset as usize..] {
                    *w /= sum;
                }
            } else {
                for w in &mut weights[weight_offset as usize..] {
                    *w = 0.0;
                }
                let nearest = center.round().clamp(0.0, max_src) as u32;
                if (start..=end).contains(&nearest) {
                    weights[weight_offset as usize + (nearest - start) as usize] = 1.0;
                }
            }
            starts.push(start);
            counts.push(n as u8);
            offsets.push(weight_offset);
        }
        Axis {
            starts,
            counts,
            offsets,
            weights,
        }
    }
}

/// A resampler bound to one source size, one target size and one filter.
///
/// Holds the weight tables and the scratch buffer, so a caller that presents a
/// stream reuses both instead of reallocating per frame.
pub struct Scaler {
    filter: Filter,
    clamp_ringing: bool,
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    content: Rect,
    h: Axis,
    v: Axis,
    scratch: Vec<u8>,
    threads: usize,
}

impl Scaler {
    /// Pixels below this are resampled on the calling thread: splitting such
    /// a small image costs more in thread setup than it saves.
    const PARALLEL_THRESHOLD: usize = 250_000;

    /// Build a scaler for `src` -> `dst`. `clamp_ringing` suppresses the
    /// negative lobes of bicubic/Lanczos3 by clamping each output sample to the
    /// range of the source samples it was built from, which is what keeps a
    /// bright burned-in subtitle from growing a dark rim or a white halo.
    pub fn new(
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
        filter: Filter,
        clamp_ringing: bool,
    ) -> Option<Scaler> {
        if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
            return None;
        }
        let content = fit_contain(src_w, src_h, dst_w, dst_h);
        let h = Axis::build(src_w, content.w, filter);
        let v = Axis::build(src_h, content.h, filter);
        // Intermediate is 8-bit RGBA: half the traffic of a float buffer, and the
        // rounding it adds is at most half a code value per channel.
        let scratch = vec![0u8; content.w as usize * src_h as usize * 4];
        let threads = std::env::var("VFM_SCALE_THREADS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(1)
            })
            .clamp(1, 16);
        Some(Scaler {
            filter,
            clamp_ringing: clamp_ringing && filter.has_negative_lobes(),
            src_w,
            src_h,
            dst_w,
            dst_h,
            content,
            h,
            v,
            scratch,
            threads,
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

    /// Worker threads this scaler may use for its current geometry (1 for
    /// frames below the parallel threshold).
    pub fn threads(&self) -> usize {
        self.thread_count(self.content.h as usize)
    }

    /// True when this scaler is a pure 1:1 copy of the source, i.e. the caller
    /// can skip the resample entirely.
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
        self.fill_bars(dst);
        if self.filter == Filter::Point {
            self.point(src, dst);
            return;
        }
        let mut scratch = core::mem::take(&mut self.scratch);
        self.horizontal(src, &mut scratch);
        self.vertical(&scratch, dst);
        self.scratch = scratch;
    }

    /// Paint everything outside the image area opaque black, so the picture that
    /// lands in `dst` is the same rectangle the renderer's `contain` fit would
    /// have produced. Zero work when the aspect matches exactly (the usual
    /// fullscreen case).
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

    /// Nearest neighbour without the float pipeline: one tap per axis, so the
    /// scratch buffer and the arithmetic would only add cost.
    fn point(&self, src: &[u8], dst: &mut [u8]) {
        let src_stride = self.src_w as usize * 4;
        let dst_stride = self.dst_w as usize * 4;
        let x0 = self.content.x as usize * 4;
        let width = self.content_stride();
        for row in 0..self.content.h as usize {
            let (start, _) = self.v.taps(row);
            let s = &src[start as usize * src_stride..start as usize * src_stride + src_stride];
            let base = (self.content.y as usize + row) * dst_stride + x0;
            let out = &mut dst[base..base + width];
            for x in 0..self.content.w as usize {
                let (hs, _) = self.h.taps(x);
                let sx = hs as usize * 4;
                out[x * 4..x * 4 + 4].copy_from_slice(&s[sx..sx + 4]);
            }
        }
    }

    fn content_stride(&self) -> usize {
        self.content.w as usize * 4
    }

    fn horizontal(&self, src: &[u8], scratch: &mut [u8]) {
        let stride = self.src_w as usize * 4;
        let rows = self.src_h as usize;
        let width = self.content_stride();
        let do_band = |r0: usize, r1: usize, scratch: &mut [u8]| {
            for row in r0..r1 {
                let s = &src[row * stride..row * stride + stride];
                let local = row - r0;
                let o = &mut scratch[local * width..local * width + width];
                self.horizontal_row(s, o);
            }
        };
        let threads = self.thread_count(rows);
        if threads <= 1 {
            do_band(0, rows, scratch);
            return;
        }
        let rows_per_band = rows.div_ceil(threads);
        std::thread::scope(|scope| {
            let mut rest = scratch;
            let mut row = 0usize;
            while row < rows {
                let take = rows_per_band.min(rows - row);
                let (band, tail) = rest.split_at_mut(take * width);
                rest = tail;
                let start = row;
                scope.spawn(move || do_band(start, start + take, band));
                row += take;
            }
        });
    }

    fn horizontal_row(&self, s: &[u8], o: &mut [u8]) {
        for x in 0..self.content.w as usize {
            let (start, taps) = self.h.taps(x);
            let base = start as usize * 4;
            let mut acc = [0.0f32; 4];
            for (px, &w) in s[base..].as_chunks::<4>().0.iter().zip(taps) {
                acc[0] += px[0] as f32 * w;
                acc[1] += px[1] as f32 * w;
                acc[2] += px[2] as f32 * w;
                acc[3] += px[3] as f32 * w;
            }
            if self.clamp_ringing {
                clamp_to_taps(&mut acc, &s[base..base + taps.len() * 4]);
            }
            for c in 0..4 {
                o[x * 4 + c] = acc[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    fn vertical(&self, scratch: &[u8], dst: &mut [u8]) {
        let width = self.content_stride();
        let dst_stride = self.dst_w as usize * 4;
        let x0 = self.content.x as usize * 4;
        let x1 = x0 + width;
        let rows = self.content.h as usize;
        let do_band = |r0: usize, r1: usize, dst: &mut [u8]| {
            for row in r0..r1 {
                let out_row = (row - r0) * dst_stride;
                let out = &mut dst[out_row + x0..out_row + x1];
                let (vstart, vtaps) = self.v.taps(row);
                for x in 0..self.content.w as usize {
                    let start = vstart;
                    let taps = vtaps;
                    let mut acc = [0.0f32; 4];
                    let xo = x * 4;
                    for (k, &w) in taps.iter().enumerate() {
                        let src_row = (start as usize + k) * width + xo;
                        let px = &scratch[src_row..src_row + 4];
                        acc[0] += px[0] as f32 * w;
                        acc[1] += px[1] as f32 * w;
                        acc[2] += px[2] as f32 * w;
                        acc[3] += px[3] as f32 * w;
                    }
                    if self.clamp_ringing {
                        clamp_to_scratch_taps(
                            &mut acc,
                            scratch,
                            width,
                            x,
                            start as usize,
                            taps.len(),
                        );
                    }
                    for c in 0..4 {
                        out[x * 4 + c] = acc[c].round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        };
        let threads = self.thread_count(rows);
        if threads <= 1 {
            do_band(0, rows, &mut dst[self.content.y as usize * dst_stride..]);
            return;
        }
        let rows_per_band = rows.div_ceil(threads);
        std::thread::scope(|scope| {
            let mut rest = &mut dst[(self.content.y as usize) * dst_stride..];
            let mut row = 0usize;
            while row < rows {
                let take = rows_per_band.min(rows - row);
                let (band, tail) = rest.split_at_mut(take * dst_stride);
                rest = tail;
                let start = row;
                scope.spawn(move || do_band(start, start + take, band));
                row += take;
            }
        });
    }

    fn thread_count(&self, rows: usize) -> usize {
        let pixels = self.content.w as usize * self.content.h as usize;
        if pixels < Self::PARALLEL_THRESHOLD {
            return 1;
        }
        self.threads.min(rows).max(1)
    }
}

fn clamp_to_taps(acc: &mut [f32; 4], taps: &[u8]) {
    for c in 0..4 {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for px in taps.as_chunks::<4>().0 {
            let v = px[c] as f32;
            lo = lo.min(v);
            hi = hi.max(v);
        }
        acc[c] = acc[c].clamp(lo, hi);
    }
}

fn clamp_to_scratch_taps(
    acc: &mut [f32; 4],
    scratch: &[u8],
    stride: usize,
    x: usize,
    start: usize,
    count: usize,
) {
    for c in 0..4 {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for k in 0..count {
            let v = scratch[(start + k) * stride + x * 4 + c] as f32;
            lo = lo.min(v);
            hi = hi.max(v);
        }
        acc[c] = acc[c].clamp(lo, hi);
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
    fn ringing_clamp_removes_overshoot_that_lanczos_really_has() {
        // A 4x upscale of a hard step: unclamped Lanczos3 must overshoot, and
        // the clamp must keep every sample inside the source range.
        let src = frame(16, 16, |x, _| {
            if x < 8 {
                [60, 60, 60, 255]
            } else {
                [220, 220, 220, 255]
            }
        });
        let raw = scaled(&src, 16, 16, 64, 64, Filter::Lanczos3, false);
        let clamped = scaled(&src, 16, 16, 64, 64, Filter::Lanczos3, true);
        let row =
            |img: &[u8], y: usize| -> Vec<u8> { (0..64).map(|x| img[(y * 64 + x) * 4]).collect() };
        let raw_row = row(&raw, 32);
        let lo = *raw_row.iter().min().unwrap();
        let hi = *raw_row.iter().max().unwrap();
        assert!(lo < 60 || hi > 220, "no ringing to clamp: lo {lo} hi {hi}");
        let clamped_row = row(&clamped, 32);
        assert!(
            clamped_row.iter().all(|v| (60..=220).contains(v)),
            "clamped Lanczos3 left the source range: {:?}",
            clamped_row
                .iter()
                .filter(|v| !(60..=220).contains(*v))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn ringing_clamp_is_a_no_op_for_linear_filters() {
        let src = frame(32, 8, |x, y| [((x * 5 + y * 3) % 256) as u8, 0, 0, 255]);
        for f in [Filter::Point, Filter::Bilinear] {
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
