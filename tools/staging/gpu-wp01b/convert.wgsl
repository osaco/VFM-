// VFM video conversion shader.
//
// Converts libVLC decoder output into the single texture format Slint can
// import (`Rgba8Unorm`, see `crates/app/src/gpu.rs`). Two source layouts are
// handled by one pipeline:
//
//   * planar YUV 4:2:0 (NV12: interleaved UV — or I420, which the host
//     interleaves into the same Rg8 plane before upload)
//   * packed Rv32, i.e. B,G,R,unused bytes on little-endian Windows
//
// Colour conversion is the standard non-constant-luma YCbCr -> RGB matrix, with
// the range and matrix coefficients selected by the uniform. Doing this here
// instead of on the CPU is the entire point of the module: the previous scalar
// loop cost 12.48 ms/frame at 1080p and 317.07 ms/frame at 4K (docs/spike.md).

struct Params {
    // 1 when chroma is interleaved (NV12), 0 for I420.
    nv12: u32,
    // 1 when the source is packed BGRA rather than planar YUV.
    swizzle: u32,
    // 0 = BT.601, 1 = BT.709.
    matrix: u32,
    // 1 = full range (0..255), 0 = limited/studio range (16..235 / 16..240).
    full_range: u32,
    // Chroma extent as a fraction of the luma extent (0.5 for 4:2:0).
    uv_scale: vec2<f32>,
    _pad: vec2<u32>,
}

// `textureLoad` is used throughout (no sampler): the conversion must never
// blend across texel boundaries, because that would smear chroma edges.
@group(0) @binding(0) var luma_texture: texture_2d<f32>;
@group(0) @binding(1) var chroma_texture: texture_2d<f32>;
@group(0) @binding(2) var<uniform> params: Params;

// Full-screen triangle: no vertex buffer, and it covers the target exactly.
// index 0 -> (-1,-1), index 1 -> (3,-1), index 2 -> (-1,3), which is the
// standard oversized triangle that clips to the whole render target.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = select(-1.0, 3.0, index == 1u);
    let y = select(-1.0, 3.0, index == 2u);
    return vec4<f32>(x, y, 0.0, 1.0);
}

// Scale a limited-range sample into the 0..1 unit interval.
fn to_full_range(value: f32, limited: bool) -> f32 {
    if limited {
        // 16..235 for luma and 16..240 for chroma; the shared 16/219 scale is
        // the usual approximation and keeps one code path.
        return clamp((value * 255.0 - 16.0) / 219.0, 0.0, 1.0);
    }
    return clamp(value, 0.0, 1.0);
}

fn yuv_to_rgb(y: f32, u: f32, v: f32) -> vec3<f32> {
    let limited = params.full_range == 0u;

    // Y is in 16..235 (or 0..255) and Cb/Cr are centred on 128.
    let yf = to_full_range(y, limited);
    var cb = u - 0.5;
    var cr = v - 0.5;
    if limited {
        // Rescale the 16..240 chroma span to -0.5..0.5.
        cb = cb * (255.0 / 224.0);
        cr = cr * (255.0 / 224.0);
    }

    var r: f32;
    var g: f32;
    var b: f32;
    if params.matrix == 1u {
        // BT.709
        r = yf + 1.5748 * cr;
        g = yf - 0.1873 * cb - 0.4681 * cr;
        b = yf + 1.8556 * cb;
    } else {
        // BT.601
        r = yf + 1.402 * cr;
        g = yf - 0.3441 * cb - 0.7141 * cr;
        b = yf + 1.772 * cb;
    }
    return clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(luma_texture));
    // Pixel centre, in normalised luma coordinates.
    let uv = position.xy / size;

    if params.swizzle == 1u {
        // Packed Rv32 on little-endian: byte 0 = B, 1 = G, 2 = R, 3 = unused.
        let texel = textureLoad(luma_texture, vec2<i32>(position.xy), 0);
        return vec4<f32>(texel.b, texel.g, texel.r, 1.0);
    }

    let y = textureLoad(luma_texture, vec2<i32>(position.xy), 0).r;
    // 4:2:0: the chroma plane is half size, so sample at half the coordinate.
    let chroma_pos = vec2<i32>(floor(position.xy * params.uv_scale));
    let chroma = textureLoad(chroma_texture, chroma_pos, 0);
    let rgb = yuv_to_rgb(y, chroma.r, chroma.g);
    return vec4<f32>(rgb, 1.0);
}
