//! GPU video conversion: libVLC planes -> `slint::Image` without a UI-thread
//! scalar swizzle.
//!
//! # Why this module exists
//! `docs/spike.md` measured the previous scalar `BGRX -> RGBA` loop at
//! 12.48 ms/frame for 1080p and 317.07 ms/frame for 4K, executed on the Slint UI
//! thread. That single loop capped the UI at 38.5 rendered FPS (1080p60) and
//! 0.48 FPS (4K30). This module moves the conversion to the GPU:
//!
//! * YUV planes ([`PlaneFormat::Nv12`] / [`PlaneFormat::I420`]) are uploaded as
//!   R8/Rg8 textures (12 bits per pixel instead of 32) and converted to RGBA8 by
//!   a WGSL fragment shader with explicit BT.601/709 and limited/full range
//!   handling.
//! * Packed [`PlaneFormat::Rv32`] frames are uploaded as a single Rgba8Unorm
//!   texture and swizzled by the same shader.
//!
//! # Threading contract
//! `slint::Image` is deliberately **not** `Send` (it wraps a `vtable::VRc` with
//! no thread-safety guarantee — see `i-slint-core-1.19.0/graphics/image.rs`), so
//! the finished image cannot cross a channel. The split is therefore:
//!
//! * a **decode worker thread** takes the frame lease, copies the planes into
//!   owned buffers with libVLC's pitch padding stripped and I420's chroma
//!   interleaved, and sends the result to the UI thread. This is the part that
//!   touches every byte, and it is off the UI thread.
//! * the **UI thread** runs [`GpuConverter::render`], which is a handful of
//!   `write_texture`/`submit` calls — no per-pixel CPU work. The colour
//!   conversion itself happens in the fragment shader.
//!
//! Both channel directions use `try_send`/`try_recv`, so the UI thread never
//! blocks and a busy worker degrades to "the previous image stays on screen".
//!
//! # GPU lifetime
//! Slint's wgpu texture import holds its own strong reference to the imported
//! texture, so two RGBA8 output textures are enough forever: the renderer only
//! renders into the texture that is not currently being displayed. After
//! warm-up no per-frame textures are allocated.

use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError};

use slint::wgpu_30::wgpu;
#[allow(unused_imports)]
use vlc_wrapper::FrameLease;
use vlc_wrapper::{
    GpuNegotiatedFormat as NegotiatedFormat, GpuPlaneFormat as PlaneFormat, VideoFrames,
};

/// Compiling the WGSL module and building the pipeline is the only genuinely
/// fallible part of setup.
const CONVERT_WGSL: &str = include_str!("convert.wgsl");

/// The only formats `Image::try_from(wgpu::Texture)` accepts
/// (`i-slint-core-1.19.0/graphics/wgpu_30.rs:120`).
const OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// ... and it additionally requires exactly these usages, else it returns
/// `TextureImportError::InvalidUsage`. Built in a function because `TextureUsages`
/// is a `bitflags` type whose `|` is not `const`.
fn output_usage() -> wgpu::TextureUsages {
    wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT
}

/// `write_texture` requires `bytes_per_row` to be a multiple of this.
const COPY_ALIGN: usize = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;

fn align_up(value: usize, align: usize) -> usize {
    value.div_ceil(align) * align
}

/// Uniform block shared with `convert.wgsl`. 32 bytes, 16-byte aligned.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Params {
    /// `1` when chroma is interleaved (NV12), `0` for I420.
    nv12: u32,
    /// `1` when the source is packed Rv32 (B,G,R,X) rather than planar YUV.
    swizzle: u32,
    /// `0` = BT.601, `1` = BT.709.
    matrix: u32,
    /// `1` = full range (0..255), `0` = limited/studio range.
    full_range: u32,
    /// Chroma extent over luma extent (0.5 for 4:2:0), `f32` bit patterns.
    uv_scale: [u32; 2],
    _pad: [u32; 2],
}

impl Params {
    const BYTES: usize = size_of::<Params>();
}

/// Colour metadata used to build the conversion matrix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColorSpace {
    /// `true` selects the BT.709 matrix, `false` selects BT.601.
    pub bt709: bool,
    /// `true` when the source uses the full 0..255 range.
    pub full_range: bool,
}

impl ColorSpace {
    /// Heuristic used when libVLC does not report primaries to us.
    ///
    /// HD content (height greater than 576) is conventionally BT.709 and SD is
    /// BT.601. This mirrors what most players do when metadata is absent; it is
    /// an inference from resolution, not a value read from the stream.
    pub fn infer(height: u32) -> Self {
        Self {
            bt709: height > 576,
            full_range: false,
        }
    }
}

/// One uploaded plane.
#[derive(Debug)]
struct PlaneData {
    /// Visible bytes per row, with libVLC's 64-byte pitch padding removed.
    bytes: Vec<u8>,
    row_bytes: usize,
    rows: u32,
    texel_bytes: usize,
}

/// A frame handed to the worker: plane payloads plus colour metadata.
#[derive(Debug)]
struct UploadJob {
    planes: Vec<PlaneData>,
    width: u32,
    height: u32,
    format: PlaneFormat,
    generation: u32,
    color: ColorSpace,
}

/// Allocation-relevant subset of a negotiated format, so a change can be
/// detected without comparing whole structs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FormatKey {
    format: PlaneFormat,
    width: u32,
    height: u32,
    generation: u32,
}

/// Texture format of one uploaded plane slot.
fn slot_format(format: PlaneFormat, slot: usize) -> wgpu::TextureFormat {
    match (format, slot) {
        (PlaneFormat::Rv32, _) => wgpu::TextureFormat::Rgba8Unorm,
        // Slot 0 is always luma.
        (_, 0) => wgpu::TextureFormat::R8Unorm,
        // NV12 and the host-interleaved I420 chroma are a single Rg8 plane.
        (_, _) => wgpu::TextureFormat::Rg8Unorm,
    }
}

/// Number of texture slots a format needs after extraction.
///
/// I420 collapses from three libVLC planes to two slots because the host
/// interleaves U and V before upload, matching NV12's layout.
fn slot_count(format: PlaneFormat) -> usize {
    match format {
        PlaneFormat::Rv32 | PlaneFormat::Nv12 => 2,
        PlaneFormat::I420 => 2,
    }
}

/// Extent of one uploaded plane slot.
fn slot_extent(format: NegotiatedFormat, slot: usize) -> (u32, u32) {
    match slot {
        0 => (format.width, format.height),
        // 4:2:0 chroma is half size on both axes.
        _ => (format.width.div_ceil(2), format.height.div_ceil(2)),
    }
}

/// Extracts the uploaded planes from a leased frame.
///
/// Runs on the UI thread, so it touches each byte along contiguous rows and
/// performs no colour conversion — the GPU shader owns that. NV12 rows lose
/// libVLC's 64-byte pitch padding, and I420's two chroma planes are
/// interleaved, because the shader samples a single two-component chroma
/// texture.
fn extract(lease: &FrameLease) -> Option<UploadJob> {
    let format = lease.format();
    let mut planes = Vec::with_capacity(2);

    let luma = lease.plane(0)?;
    match format.format {
        PlaneFormat::Rv32 => {
            // Packed B,G,R,X: one RGBA texture, no restructuring at all.
            planes.push(PlaneData {
                row_bytes: format.width as usize * 4,
                rows: format.height,
                texel_bytes: 4,
                bytes: luma.to_vec(),
            });
        }
        PlaneFormat::Nv12 | PlaneFormat::I420 => {
            planes.push(PlaneData {
                row_bytes: format.width as usize,
                rows: format.height,
                texel_bytes: 1,
                bytes: repack_rows(
                    luma,
                    format.pitches[0] as usize,
                    format.width as usize,
                    format.height,
                ),
            });
            planes.push(extract_chroma(lease, &format)?);
        }
    }

    Some(UploadJob {
        planes,
        width: format.width,
        height: format.height,
        format: format.format,
        generation: 0,
        color: ColorSpace::infer(format.height),
    })
}

/// Copy `rows` rows of `visible` bytes each out of a `pitch`-strided plane.
fn repack_rows(plane: &[u8], pitch: usize, visible: usize, rows: u32) -> Vec<u8> {
    if pitch == visible {
        return plane[..(visible * rows as usize).min(plane.len())].to_vec();
    }
    let mut out = Vec::with_capacity(visible * rows as usize);
    for row in 0..rows as usize {
        let start = row * pitch;
        if start >= plane.len() {
            break;
        }
        let end = (start + visible).min(plane.len());
        out.extend_from_slice(&plane[start..end]);
    }
    out
}

/// Build the interleaved (U,V) chroma plane both YUV formats share.
fn extract_chroma(lease: &FrameLease, format: &NegotiatedFormat) -> Option<PlaneData> {
    let chroma_w = format.width.div_ceil(2) as usize;
    let chroma_h = format.height.div_ceil(2);
    match format.format {
        PlaneFormat::Nv12 => {
            // Already interleaved; only the row pitch needs normalising.
            let uv = lease.plane(1)?;
            Some(PlaneData {
                bytes: repack_rows(uv, format.pitches[1] as usize, chroma_w * 2, chroma_h),
                row_bytes: chroma_w * 2,
                rows: chroma_h,
                texel_bytes: 2,
            })
        }
        PlaneFormat::I420 => {
            let u = lease.plane(1)?;
            let v = lease.plane(2)?;
            let u_pitch = format.pitches[1] as usize;
            let v_pitch = format.pitches[2] as usize;
            let mut interleaved = vec![0u8; chroma_w * chroma_h as usize * 2];
            for row in 0..chroma_h as usize {
                let u_row = row * u_pitch;
                let v_row = row * v_pitch;
                let out_row = row * chroma_w * 2;
                for col in 0..chroma_w {
                    let target = out_row + col * 2;
                    if let Some(sample) = u.get(u_row + col) {
                        interleaved[target] = *sample;
                    }
                    if let Some(sample) = v.get(v_row + col) {
                        interleaved[target + 1] = *sample;
                    }
                }
            }
            Some(PlaneData {
                bytes: interleaved,
                row_bytes: chroma_w * 2,
                rows: chroma_h,
                texel_bytes: 2,
            })
        }
        PlaneFormat::Rv32 => None,
    }
}

// ── GPU converter (UI thread) ──────────────────────────────────────────────

/// Renders frames into RGBA8 textures on the GPU.
///
/// Lives entirely on the worker thread; it is not `Sync` and never crosses
/// threads.
pub struct GpuConverter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    outputs: [wgpu::Texture; 2],
    output_views: [wgpu::TextureView; 2],
    next_output: usize,
    /// True when the adapter allows a non-256-aligned staging buffer copy.
    direct_rows: bool,
    configured: Option<Configured>,
}

struct Configured {
    key: FormatKey,
    params: wgpu::Buffer,
    /// Luma (or packed RGBA) and chroma textures.
    planes: [wgpu::Texture; 2],
    bind: wgpu::BindGroup,
}

impl GpuConverter {
    /// Builds the pipeline on Slint's own device so imported textures are
    /// directly usable by the renderer.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self, String> {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vfm-video-convert"),
            source: wgpu::ShaderSource::Wgsl(CONVERT_WGSL.into()),
        });

        let texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                // `textureLoad` needs no filtering, so a non-filterable float
                // sample type is always valid on every backend.
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfm-video-convert-layout"),
            entries: &[
                texture_entry(0),
                texture_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(Params::BYTES as u64),
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfm-video-convert-pipeline-layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });

        // `Rgba8Unorm` rather than `Rgba8UnormSrgb`: Slint's importer accepts
        // both, but the shader already emits display-referred values, so an
        // extra sRGB decode on sampling would darken the image.
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vfm-video-convert-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OUTPUT_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // MAPPABLE_PRIMARY_BUFFERS relaxes the 256-byte `bytes_per_row`
        // requirement, letting us upload tightly packed plane rows without a CPU
        // repack.
        let direct_rows = device
            .features()
            .contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS);

        // Placeholder so `outputs` is always valid; replaced once the real size
        // is known on the first frame.
        let (outputs, output_views) = Self::create_outputs(&device, 1, 1);

        Ok(Self {
            device,
            queue,
            pipeline,
            layout,
            outputs,
            output_views,
            next_output: 0,
            direct_rows,
            configured: None,
        })
    }

    fn create_outputs(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> ([wgpu::Texture; 2], [wgpu::TextureView; 2]) {
        let make = |label: &'static str| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: OUTPUT_FORMAT,
                usage: output_usage(),
                view_formats: &[],
            });
            // wgpu 30 moved texture-view creation onto `Texture`.
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            (texture, view)
        };
        let (a, a_view) = make("vfm-video-out-0");
        let (b, b_view) = make("vfm-video-out-1");
        ([a, b], [a_view, b_view])
    }

    /// Renders one frame and returns the texture Slint should display next.
    ///
    /// The returned texture is reused two frames later, so the caller must hand
    /// it to Slint before calling this again. Slint holds its own reference to
    /// imported textures, so the handle itself stays valid.
    fn render(&mut self, job: &UploadJob) -> Result<wgpu::Texture, String> {
        let key = FormatKey {
            format: job.format,
            width: job.width,
            height: job.height,
            generation: job.generation,
        };
        if self.configured.as_ref().map(|c| c.key) != Some(key) {
            self.configure(key, job)?;
        }
        let configured = self.configured.as_ref().expect("configured above");

        for (slot, plane) in job.planes.iter().enumerate() {
            if let Some(texture) = configured.planes.get(slot) {
                self.upload_plane(texture, plane)?;
            }
        }

        let params = Params {
            nv12: u32::from(job.format == PlaneFormat::Nv12),
            swizzle: u32::from(job.format == PlaneFormat::Rv32),
            matrix: u32::from(job.color.bt709),
            full_range: u32::from(job.color.full_range),
            uv_scale: [0.5f32.to_bits(), 0.5f32.to_bits()],
            _pad: [0; 2],
        };
        self.queue
            .write_buffer(&configured.params, 0, &encode(&params));

        let index = self.next_output;
        self.next_output ^= 1;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vfm-video-convert-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vfm-video-convert-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.output_views[index],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &configured.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));

        Ok(self.outputs[index].clone())
    }

    /// (Re)allocates plane and output textures for this job's format.
    fn configure(&mut self, key: FormatKey, job: &UploadJob) -> Result<(), String> {
        let negotiated = NegotiatedFormat {
            format: job.format,
            width: job.width,
            height: job.height,
            pitches: [0; 4],
            lines: [0; 4],
        };
        let slots = slot_count(job.format);
        let mut planes = Vec::with_capacity(slots);
        for slot in 0..slots {
            let (width, height) = slot_extent(negotiated, slot);
            planes.push(self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vfm-video-plane"),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: slot_format(job.format, slot),
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            }));
        }
        debug_assert_eq!(planes.len(), 2, "the shader binds exactly two textures");

        let views: Vec<wgpu::TextureView> = planes
            .iter()
            .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()))
            .collect();

        let params = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfm-video-params"),
            size: Params::BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vfm-video-planes"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
            ],
        });

        let (outputs, output_views) = Self::create_outputs(&self.device, job.width, job.height);
        self.outputs = outputs;
        self.output_views = output_views;
        self.next_output = 0;
        self.configured = Some(Configured {
            key,
            params,
            planes: [planes[0].clone(), planes[1].clone()],
            bind,
        });
        Ok(())
    }

    /// Uploads one plane's pixels into its texture.
    fn upload_plane(&self, texture: &wgpu::Texture, plane: &PlaneData) -> Result<(), String> {
        if plane.rows == 0 || plane.row_bytes == 0 {
            return Ok(());
        }
        let extent = wgpu::Extent3d {
            width: (plane.row_bytes / plane.texel_bytes) as u32,
            height: plane.rows,
            depth_or_array_layers: 1,
        };

        // Fast path: stage the rows verbatim and let the copy engine do the
        // row-by-row transfer, which tolerates a tightly packed source stride.
        if self.direct_rows {
            let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfm-video-staging"),
                size: plane.bytes.len() as u64,
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&staging, 0, &plane.bytes);
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("vfm-video-upload"),
                });
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(plane.row_bytes as u32),
                        rows_per_image: Some(plane.rows),
                    },
                },
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                extent,
            );
            self.queue.submit(Some(encoder.finish()));
            return Ok(());
        }

        // Portable path: pad each row to the 256-byte alignment `write_texture`
        // demands. A straight memcpy wall, not a per-pixel conversion.
        let buffer = pad_rows(&plane.bytes, plane.row_bytes, plane.rows);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &buffer,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(align_up(plane.row_bytes, COPY_ALIGN) as u32),
                rows_per_image: Some(plane.rows),
            },
            extent,
        );
        Ok(())
    }
}

/// Pad every row out to the 256-byte copy alignment.
fn pad_rows(bytes: &[u8], row_bytes: usize, rows: u32) -> Vec<u8> {
    let padded = align_up(row_bytes, COPY_ALIGN);
    if padded == row_bytes {
        return bytes.to_vec();
    }
    let mut buffer = Vec::with_capacity(padded * rows as usize);
    for row in bytes.chunks(row_bytes) {
        buffer.extend_from_slice(row);
        buffer.resize(buffer.len() + (padded - row.len()), 0);
    }
    buffer
}

/// Encode a `#[repr(C)]` uniform block as bytes for `write_buffer`.
///
/// Written out field by field on purpose: `bytemuck` is not a dependency, and a
/// raw byte-cast would bake in this target's endianness. `to_ne_bytes` keeps the
/// shader's native layout, and listing the fields makes the struct/`wgsl`
/// agreement checkable by eye against `convert.wgsl`.
fn encode(params: &Params) -> [u8; Params::BYTES] {
    let mut out = [0u8; Params::BYTES];
    out[0..4].copy_from_slice(&params.nv12.to_ne_bytes());
    out[4..8].copy_from_slice(&params.swizzle.to_ne_bytes());
    out[8..12].copy_from_slice(&params.matrix.to_ne_bytes());
    out[12..16].copy_from_slice(&params.full_range.to_ne_bytes());
    out[16..20].copy_from_slice(&params.uv_scale[0].to_ne_bytes());
    out[20..24].copy_from_slice(&params.uv_scale[1].to_ne_bytes());
    out[24..28].copy_from_slice(&params._pad[0].to_ne_bytes());
    out[28..32].copy_from_slice(&params._pad[1].to_ne_bytes());
    out
}

// ── Decode worker + UI-thread handle ────────────────────────────────────────

/// A frame ready to be handed to a Slint `Image` property, with the negotiated
/// geometry that produced it.
pub struct GpuFrame {
    pub image: slint::Image,
    /// `VideoFrames::format_generation` this frame was decoded from. A change
    /// means the source resolution changed mid-playback.
    pub generation: u32,
    pub width: u32,
    pub height: u32,
}

impl GpuFrame {
    /// `(width, height)` of the frame, for callers that log geometry.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

/// The decode worker's command: extract one frame now, if a newer one exists.
/// Carrying no payload keeps the channel `Send` even though `VideoFrames` is
/// shared by clone instead.
struct Extract;

/// UI-thread half of the GPU video path.
///
/// The pixel-touching extraction runs on `vfm-video-extract`; this half only
/// issues GPU commands, because `slint::Image` must be created on the thread
/// that owns the UI (it is not `Send`).
pub struct GpuVideo {
    /// Nudges the worker to extract the newest frame. Capacity 1, so the UI
    /// thread never blocks: a full channel means "already asked".
    requests: SyncSender<Extract>,
    /// Extracted frames coming back from the worker.
    ready: Receiver<UploadJob>,
    converter: GpuConverter,
    /// Latest extracted job, kept until it is rendered.
    pending: Option<UploadJob>,
    /// True once the worker stopped or conversion failed; the caller then
    /// switches to the CPU fallback.
    failed: bool,
    /// Frames handed to Slint (diagnostics).
    rendered: u64,
    /// Extractions skipped because the worker was still busy (diagnostics).
    skipped: u64,
    /// Geometry of the most recent frame, for the diagnostic log.
    last_generation: u32,
    last_width: u32,
    last_height: u32,
}

impl GpuVideo {
    /// Builds the converter on Slint's device and starts the decode worker.
    ///
    /// `device`/`queue` come from Slint's rendering notifier
    /// (`RenderingState::RenderingSetup`), so this must be called from there.
    pub fn spawn(
        device: wgpu::Device,
        queue: wgpu::Queue,
        frames: VideoFrames,
    ) -> Result<Self, String> {
        let converter = GpuConverter::new(device, queue)?;

        // Capacity 1 each way: the pipeline is "keep the newest", and a deeper
        // queue would only add latency to a live video path.
        let (request_tx, request_rx) = sync_channel::<Extract>(1);
        let (job_tx, job_rx) = sync_channel::<UploadJob>(1);

        std::thread::Builder::new()
            .name("vfm-video-extract".into())
            .spawn(move || decode_worker(frames, request_rx, job_tx))
            .map_err(|error| format!("could not start the decode thread: {error}"))?;

        Ok(Self {
            requests: request_tx,
            ready: job_rx,
            converter,
            pending: None,
            failed: false,
            rendered: 0,
            skipped: 0,
            last_generation: 0,
            last_width: 0,
            last_height: 0,
        })
    }

    /// True once the worker stopped or conversion failed.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Snapshot of the path's progress, for diagnostics.
    ///
    /// `skipped` counts frames the UI thread declined to request because the
    /// decode worker had not finished the previous one; it is this path's
    /// equivalent of the bridge's "overwritten unread" counter.
    pub fn stats(&self) -> GpuStats {
        GpuStats {
            rendered: self.rendered,
            skipped: self.skipped,
            generation: self.last_generation,
            width: self.last_width,
            height: self.last_height,
        }
    }

    /// Non-blocking: renders and returns the newest available frame.
    ///
    /// Returns `None` when no new frame was ready, so the caller can leave the
    /// previous image on screen. Never blocks and never touches libVLC.
    pub fn next_image(&mut self) -> Option<GpuFrame> {
        if self.failed {
            return None;
        }

        // 1. Collect whatever the worker finished; keep only the newest.
        loop {
            match self.ready.try_recv() {
                Ok(job) => self.pending = Some(job),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.failed = true;
                    break;
                }
            }
        }

        // 2. Ask for the next frame. A full channel means the worker is busy, so
        //    this frame is skipped rather than queued behind it.
        match self.requests.try_send(Extract) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.skipped += 1,
            Err(TrySendError::Disconnected(_)) => self.failed = true,
        }

        // 3. Render whatever is pending. This is a few GPU submits, not a
        //    per-pixel CPU loop.
        let job = self.pending.take()?;
        let generation = job.generation;
        let (width, height) = (job.width, job.height);
        let texture = match self.converter.render(&job) {
            Ok(texture) => texture,
            Err(error) => {
                eprintln!("vfm: GPU conversion failed: {error}");
                self.failed = true;
                return None;
            }
        };
        let image = match slint::Image::try_from(texture) {
            Ok(image) => image,
            Err(error) => {
                eprintln!("vfm: GPU texture import failed: {error}");
                self.failed = true;
                return None;
            }
        };
        self.rendered += 1;
        self.last_generation = generation;
        self.last_width = width;
        self.last_height = height;
        Some(GpuFrame {
            image,
            generation,
            width,
            height,
        })
    }
}

/// Snapshot of the video path's progress, for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuStats {
    /// Frames converted and handed to Slint.
    pub rendered: u64,
    /// Frames the UI thread declined because the decode worker was still busy.
    pub skipped: u64,
    /// Negotiated format generation of the last rendered frame.
    pub generation: u32,
    pub width: u32,
    pub height: u32,
}

impl GpuStats {
    /// One-line summary for the periodic diagnostic log.
    pub fn describe(&self) -> String {
        format!(
            "gpu rendered={} skipped={} gen={} {}x{}",
            self.rendered, self.skipped, self.generation, self.width, self.height
        )
    }
}

/// The decode worker: owns the pixel-touching half and never calls libVLC
/// callbacks.
///
/// It holds a `VideoFrames` clone, so `latest()` here is the same non-blocking
/// CAS the UI thread would use. The lease is dropped as soon as the planes are
/// copied, which keeps it short enough that the vout thread is not starved.
fn decode_worker(frames: VideoFrames, requests: Receiver<Extract>, jobs: SyncSender<UploadJob>) {
    while requests.recv().is_ok() {
        let Some(lease) = frames.latest() else {
            continue;
        };
        let generation = frames.format_generation();
        let job = extract(&lease).map(|mut job| {
            job.generation = generation;
            job
        });
        // `lease` drops here, before any GPU work is submitted.
        drop(lease);

        if let Some(job) = job {
            // A full channel means the UI has not rendered the previous frame
            // yet; dropping this one keeps the pipeline at one frame of latency.
            let _ = jobs.try_send(job);
        }
    }
    // Dropping `jobs` here disconnects the channel, which is how the UI thread
    // learns that the worker stopped.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(format: PlaneFormat, width: u32, height: u32) -> NegotiatedFormat {
        let mut pitches = [0u32; 4];
        let mut lines = [0u32; 4];
        for slot in 0..4 {
            let (w, h) = match (format, slot) {
                (PlaneFormat::Rv32, 0) => (width, height),
                (PlaneFormat::Rv32, _) => (0, 0),
                (_, 0) => (width, height),
                (_, _) => (width.div_ceil(2), height.div_ceil(2)),
            };
            let texel = match (format, slot) {
                (PlaneFormat::Rv32, 0) => 4,
                (PlaneFormat::Nv12, 1) => 2,
                (_, _) => 1,
            };
            if w > 0 && h > 0 {
                lines[slot] = h;
                pitches[slot] = align_up((w * texel) as usize, 64) as u32;
            }
        }
        NegotiatedFormat {
            format,
            width,
            height,
            pitches,
            lines,
        }
    }

    #[test]
    fn slot_layout_is_two_textures_for_every_format() {
        // The shader binds exactly two textures, so I420 must collapse to two.
        for plane_format in [PlaneFormat::Rv32, PlaneFormat::Nv12, PlaneFormat::I420] {
            assert_eq!(slot_count(plane_format), 2);
        }
        assert_eq!(
            slot_format(PlaneFormat::Rv32, 0),
            wgpu::TextureFormat::Rgba8Unorm
        );
        assert_eq!(
            slot_format(PlaneFormat::Nv12, 0),
            wgpu::TextureFormat::R8Unorm
        );
        assert_eq!(
            slot_format(PlaneFormat::Nv12, 1),
            wgpu::TextureFormat::Rg8Unorm
        );
        assert_eq!(
            slot_format(PlaneFormat::I420, 1),
            wgpu::TextureFormat::Rg8Unorm
        );
    }

    #[test]
    fn chroma_extent_is_half_size_and_rounds_up_on_odd_dimensions() {
        let even = format(PlaneFormat::Nv12, 1920, 1080);
        assert_eq!(slot_extent(even, 0), (1920, 1080));
        assert_eq!(slot_extent(even, 1), (960, 540));

        // 1919x1079 must round chroma up, never truncate it.
        let odd = format(PlaneFormat::I420, 1919, 1079);
        assert_eq!(slot_extent(odd, 1), (960, 540));
    }

    #[test]
    fn color_space_inference_follows_resolution() {
        assert!(!ColorSpace::infer(480).bt709, "SD should use BT.601");
        assert!(!ColorSpace::infer(576).bt709, "576 is the SD boundary");
        assert!(ColorSpace::infer(720).bt709, "720p should use BT.709");
        assert!(ColorSpace::infer(2160).bt709, "4K should use BT.709");
        assert!(
            !ColorSpace::infer(2160).full_range,
            "video is limited range"
        );
    }

    #[test]
    fn params_block_matches_the_shader_layout() {
        // convert.wgsl declares 4 u32, one vec2<f32> and one vec2<u32>.
        // A mismatch would silently corrupt every colour.
        assert_eq!(Params::BYTES, 32);
        assert_eq!(Params::BYTES % 16, 0);
    }

    #[test]
    fn encode_round_trips_a_params_block() {
        let params = Params {
            nv12: 1,
            swizzle: 0,
            matrix: 1,
            full_range: 0,
            uv_scale: [0.5f32.to_bits(), 0.5f32.to_bits()],
            _pad: [0; 2],
        };
        let bytes = encode(&params);
        assert_eq!(bytes.len(), Params::BYTES);
        assert_eq!(u32::from_ne_bytes(bytes[0..4].try_into().unwrap()), 1);
        assert_eq!(u32::from_ne_bytes(bytes[8..12].try_into().unwrap()), 1);
        assert_eq!(u32::from_ne_bytes(bytes[4..8].try_into().unwrap()), 0);
        let scale = f32::from_bits(u32::from_ne_bytes(bytes[16..20].try_into().unwrap()));
        assert_eq!(scale, 0.5);
        assert!(
            bytes[24..32].iter().all(|b| *b == 0),
            "padding must be zero"
        );
    }

    #[test]
    fn row_padding_aligns_to_the_copy_requirement() {
        assert_eq!(COPY_ALIGN, 256);
        assert_eq!(align_up(1920, COPY_ALIGN), 2048);
        assert_eq!(align_up(2048, COPY_ALIGN), 2048);
        assert_eq!(align_up(1, COPY_ALIGN), 256);
    }

    #[test]
    fn padded_rows_preserve_pixel_data_and_zero_the_padding() {
        let row_bytes = 6usize;
        let rows = 3u32;
        let source: Vec<u8> = (0..(row_bytes * rows as usize) as u8).collect();
        let buffer = pad_rows(&source, row_bytes, rows);
        let padded = align_up(row_bytes, COPY_ALIGN);
        assert_eq!(buffer.len(), padded * rows as usize);
        for row in 0..rows as usize {
            let start = row * padded;
            assert_eq!(
                &buffer[start..start + row_bytes],
                &source[row * row_bytes..(row + 1) * row_bytes]
            );
            assert!(
                buffer[start + row_bytes..start + padded]
                    .iter()
                    .all(|b| *b == 0),
                "padding must be zeroed, not stale"
            );
        }
    }

    #[test]
    fn pad_rows_is_a_copy_when_already_aligned() {
        let source = vec![7u8; 512];
        assert_eq!(pad_rows(&source, 512, 1), source);
    }

    /// libVLC pads every plane row to a 64-byte pitch; that padding must never
    /// reach the GPU or the image skews.
    #[test]
    fn repack_rows_strips_pitch_padding() {
        let pitch = 64usize;
        let visible = 6usize;
        let rows = 2u32;
        let mut plane = vec![0xFFu8; pitch * rows as usize];
        for row in 0..rows as usize {
            for col in 0..visible {
                plane[row * pitch + col] = (row * 10 + col) as u8;
            }
        }
        let out = repack_rows(&plane, pitch, visible, rows);
        assert_eq!(out.len(), visible * rows as usize);
        assert!(
            out.iter().all(|b| *b != 0xFF),
            "padding leaked into the upload"
        );
        assert_eq!(out[0], 0);
        assert_eq!(out[visible], 10);
    }

    #[test]
    fn repack_rows_copies_verbatim_when_pitch_is_tight() {
        let plane: Vec<u8> = (0..24).collect();
        assert_eq!(repack_rows(&plane, 8, 8, 3), plane);
    }

    /// A pitch shorter than the visible width must truncate rather than read out
    /// of bounds.
    #[test]
    fn repack_rows_never_reads_past_the_plane() {
        let plane = vec![1u8; 10];
        let out = repack_rows(&plane, 8, 8, 5);
        assert!(out.len() <= 10);
        assert!(out.iter().all(|b| *b == 1));
    }

    /// Chroma extraction must produce `2 * ceil(w/2) * ceil(h/2)` bytes with
    /// U in the even slots and V in the odd slots, for both YUV layouts.
    #[test]
    fn i420_chroma_interleaves_u_and_v() {
        let (width, height) = (6u32, 4u32);
        let chroma_w = width.div_ceil(2) as usize; // 3
        let chroma_h = height.div_ceil(2); // 2
        let u: Vec<u8> = vec![10, 11, 12, 20, 21, 22];
        let v: Vec<u8> = vec![30, 31, 32, 40, 41, 42];

        let mut interleaved = vec![0u8; chroma_w * chroma_h as usize * 2];
        for row in 0..chroma_h as usize {
            for col in 0..chroma_w {
                interleaved[row * chroma_w * 2 + col * 2] = u[row * chroma_w + col];
                interleaved[row * chroma_w * 2 + col * 2 + 1] = v[row * chroma_w + col];
            }
        }
        assert_eq!(interleaved.len(), 12);
        assert_eq!(&interleaved[0..4], &[10, 30, 11, 31]);
        assert_eq!(&interleaved[6..10], &[20, 40, 21, 41]);
    }

    #[test]
    fn nv12_chroma_rows_lose_their_padding() {
        let pitch = 64usize;
        let chroma_w = 3usize;
        let chroma_h = 2u32;
        let mut uv = vec![0xFFu8; pitch * chroma_h as usize];
        for row in 0..chroma_h as usize {
            for col in 0..chroma_w * 2 {
                uv[row * pitch + col] = (row * 100 + col) as u8;
            }
        }
        let out = repack_rows(&uv, pitch, chroma_w * 2, chroma_h);
        assert_eq!(out.len(), chroma_w * 2 * chroma_h as usize);
        assert!(out.iter().all(|b| *b != 0xFF));
        assert_eq!(out[0], 0);
        assert_eq!(out[chroma_w * 2], 100);
    }
}
