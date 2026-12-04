//! Image canvas render pass (`egui_wgpu::CallbackTrait`): the loader worker
//! builds the GPU-resident [`RenderImage`] from [`ImageRendererState`] layouts;
//! each frame the canvas enqueues a [`DrawImageCallback`] to draw the tiles.

use std::sync::{Arc, Mutex};

use wgpu::util::DeviceExt;

const SHADER: &str = include_str!("render/image.wgsl");

/// Quad corner in two coordinate spaces: image-normalized [`Vertex::uv`]
/// drives the screen position, tile-normalized [`Vertex::tile_uv`] drives
/// every texture sample (tile textures are tile-sized, not image-sized).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    uv: [f32; 2],
    tile_uv: [f32; 2],
}

/// Per-frame uniforms; layout must match `Globals` in image.wgsl.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    viewport_px: [f32; 2],
    viewport_size_px: [f32; 2],
    screen_size_px: [f32; 2],
    /// Test-only: 0.0 = single tap, 1.0 = supersample. Production always 1.0.
    supersample: f32,
    /// Test-only: 0.0 = auto tap count, 2..=4 = forced K. Production always 0.
    tap_k: f32,
    tint: [f32; 4],
    sharp: f32,
    /// 1.0 when the source bytes are linear-light, else 0.0.
    linear_source: f32,
    /// 1.0 when the source is float/HDR and needs a tonemap, else 0.0.
    hdr_source: f32,
    /// Exposure in EV; only meaningful when `hdr_source` is 1.0.
    exposure: f32,
    /// 1.0 when the source carries a display ICC LUT and the user enabled it.
    icc: f32,
    /// 1.0 when transparency is ignored: the drawn alpha is forced to 1.0.
    alpha_opaque: f32,
    /// 1.0 when the source bytes are PQ-encoded BT.2020.
    pq_source: f32,
    /// 1.0 when the target is a linear (scRGB) surface.
    linear_target: f32,
    /// SDR reference white in nits, used to scale PQ luminance.
    sdr_white_nits: f32,
    /// Highlight headroom above SDR white on the HDR display.
    hdr_headroom: f32,
    /// SDR-white-relative linear -> surface units (scRGB 80-nit scale).
    linear_white_scale: f32,
    /// 1.0 when the source is linear scRGB (1.0 = 80 nits).
    scrgb_source: f32,
    /// SDR tonemap curve: 0 Reinhard, 1 ACES, 2 Hable.
    tonemap_mode: f32,
    /// Pads the uniform to its 16-byte WGSL size.
    _pad: [f32; 3],
}

/// Shared GPU state: pipeline and bind group layouts. Built once at startup
/// against the surface's format and inserted into egui_wgpu's
/// `callback_resources`; also handed to the loader worker so its bind groups
/// are created from the *same* layout objects the pipeline uses.
pub struct ImageRendererState {
    pub(crate) pipeline: wgpu::RenderPipeline,
    pub(crate) tile_layout: wgpu::BindGroupLayout,
    pub(crate) globals_layout: wgpu::BindGroupLayout,
}

impl ImageRendererState {
    /// Create against the given target format (the surface's format).
    pub(crate) fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let tile_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("photon_tile_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("photon_globals_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("photon_image_pipeline_layout"),
            bind_group_layouts: &[Some(&tile_layout), Some(&globals_layout)],
            immediate_size: 0,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("photon_image_shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: std::mem::offset_of!(Vertex, tile_uv) as u64,
                    shader_location: 1,
                },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("photon_image_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_layout)],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            pipeline,
            tile_layout,
            globals_layout,
        }
    }
}

/// Key for `callback_resources` (TypeId-keyed): insert and get must name this
/// exact type, or the callback silently draws nothing.
pub(crate) type ImageRendererHandle = Arc<ImageRendererState>;

impl ImageRendererState {
    pub(crate) fn insert_into(
        resources: &mut egui_wgpu::CallbackResources,
        handle: ImageRendererHandle,
    ) {
        resources.insert(handle);
    }

    pub(crate) fn from_resources(
        resources: &egui_wgpu::CallbackResources,
    ) -> Option<&ImageRendererHandle> {
        resources.get::<ImageRendererHandle>()
    }
}

/// One chunk of a (possibly oversized) layer with its GPU resources. The
/// vertex buffer bakes the tile's image-global quad and its 0..1 tile-local
/// sample rect.
pub(crate) struct Tile {
    pub(crate) bind_group: wgpu::BindGroup,
    pub(crate) vertex_buffer: wgpu::Buffer,
}

/// One layer (face/array entry) of an image: its tiles in row-major order.
pub(crate) struct Layer {
    pub(crate) tiles: Vec<Tile>,
}

/// One frame/page of an image: its layers plus the display duration for
/// animation frames. Still images have one frame with one or more layers.
pub(crate) struct RenderFrame {
    pub(crate) layers: Vec<Layer>,
    pub(crate) delay: Option<std::time::Duration>,
}

/// A fully GPU-resident image, ready to draw. Built by the loader worker.
pub struct RenderImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) is_cubemap: bool,
    /// The transfer function of the uploaded bytes; the shader encodes a
    /// linear-light source to display space.
    pub color_space: crate::image_loader::ColorSpace,
    /// True for a float/HDR source (`Rgba16Float`); the shader tonemaps it
    /// before the display encode.
    pub(crate) hdr: bool,
    /// True when `icc_lut` converts this image's pixels on screen.
    pub(crate) has_profile: bool,
    /// Uploaded LUT bytes (RGBA8 33³) when the source carries a profile; a
    /// no-profile image binds the 2³ identity cube and stores `None`.
    pub(crate) icc_lut: Option<Vec<u8>>,
    /// Frames share their uploaded textures with earlier streaming chunks, so
    /// appending frames does not re-upload the prefix.
    pub(crate) frames: Vec<Arc<RenderFrame>>,
    /// Animation metadata; `None` for still images and single-frame files.
    pub(crate) animation: Option<crate::image_loader::AnimationInfo>,
    /// Absolute index of `frames[0]`. An animation frame's window starts at
    /// its own index; stills and DDS always use 0.
    pub(crate) window_start: usize,
}

impl RenderImage {
    pub(crate) fn dims(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub(crate) fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub(crate) fn layer_count(&self, frame: usize) -> usize {
        self.frames.get(frame).map_or(0, |f| f.layers.len())
    }

    pub(crate) fn is_animation(&self) -> bool {
        self.animation.is_some()
    }

    /// Preloaded animation that only has its first frame; an active load
    /// replaces it with the full list.
    pub(crate) fn animation_incomplete(&self) -> bool {
        self.animation
            .as_ref()
            .is_some_and(|animation| animation.incomplete)
    }

    /// Resident index for an absolute frame index, if it is in the window.
    pub(crate) fn frame_abs_in_window(&self, frame: usize) -> Option<usize> {
        frame
            .checked_sub(self.window_start)
            .filter(|index| *index < self.frames.len())
    }
}

/// Tile-grid math: split a `width`×`height` image into chunks of at most
/// `max_dim` per side, returning `(x, y, w, h)` rects in row-major order.
/// Pure function; unit-tested.
pub(crate) fn chunk_grid(width: u32, height: u32, max_dim: u32) -> Vec<(u32, u32, u32, u32)> {
    let mut rects = Vec::new();
    let mut y = 0;
    while y < height {
        let mut x = 0;
        let ch = max_dim.min(height - y);
        while x < width {
            let cw = max_dim.min(width - x);
            rects.push((x, y, cw, ch));
            x += cw;
        }
        y += ch;
    }
    rects
}

/// Chunked GPU form of one pixel layer (`Rgba8Unorm` or `Rgba16Float`). The
/// sampler is linear; a nearest sampler must not be added (sharp scaling and
/// minification supersampling live in the shader).
pub(crate) fn build_layer(
    rgba: &[u8],
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    bytes_per_pixel: u32,
    lut_view: &wgpu::TextureView,
    ctx: &RenderContext<'_>,
) -> Layer {
    let device = ctx.device;
    let queue = ctx.queue;
    let max_dim = ctx.max_dim;
    let tile_layout = ctx.tile_layout;
    let linear = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("photon_linear_sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let bytes_per_row = width * bytes_per_pixel;

    let tiles = chunk_grid(width, height, max_dim)
        .into_iter()
        .map(|(tx, ty, tw, th)| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("photon_tile_texture"),
                size: wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });

            // The source buffer is the whole layer: point the copy at this
            // tile's first texel and keep the layer's row stride. Each copied
            // row is the full layer width; only the tile's columns are consumed.
            let src_offset =
                ty as usize * bytes_per_row as usize + tx as usize * bytes_per_pixel as usize;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: Default::default(),
                },
                &rgba[src_offset..],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    rows_per_image: None,
                    bytes_per_row: Some(bytes_per_row),
                },
                wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
            );

            let view = texture.create_view(&Default::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("photon_tile_bind_group"),
                layout: tile_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&linear),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(lut_view),
                    },
                ],
            });

            let uv_left = tx as f32 / width as f32;
            let uv_top = ty as f32 / height as f32;
            let uv_right = (tx + tw) as f32 / width as f32;
            let uv_bottom = (ty + th) as f32 / height as f32;
            let vertices = [
                Vertex {
                    uv: [uv_left, uv_top],
                    tile_uv: [0.0, 0.0],
                },
                Vertex {
                    uv: [uv_right, uv_top],
                    tile_uv: [1.0, 0.0],
                },
                Vertex {
                    uv: [uv_left, uv_bottom],
                    tile_uv: [0.0, 1.0],
                },
                Vertex {
                    uv: [uv_right, uv_top],
                    tile_uv: [1.0, 0.0],
                },
                Vertex {
                    uv: [uv_right, uv_bottom],
                    tile_uv: [1.0, 1.0],
                },
                Vertex {
                    uv: [uv_left, uv_bottom],
                    tile_uv: [0.0, 1.0],
                },
            ];
            let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("photon_tile_vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });

            Tile {
                bind_group,
                vertex_buffer,
            }
        })
        .collect();

    Layer { tiles }
}

/// The non-sRGB wgpu variant of a BC layout. The source colour space is handled
/// by the shader, so the sRGB texture formats are deliberately not used.
fn bc_texture_format(kind: crate::image_loader::BcKind) -> wgpu::TextureFormat {
    use crate::image_loader::BcKind;
    match kind {
        BcKind::Bc1 => wgpu::TextureFormat::Bc1RgbaUnorm,
        BcKind::Bc2 => wgpu::TextureFormat::Bc2RgbaUnorm,
        BcKind::Bc3 => wgpu::TextureFormat::Bc3RgbaUnorm,
        BcKind::Bc4Unorm => wgpu::TextureFormat::Bc4RUnorm,
        BcKind::Bc4Snorm => wgpu::TextureFormat::Bc4RSnorm,
        BcKind::Bc5Unorm => wgpu::TextureFormat::Bc5RgUnorm,
        BcKind::Bc5Snorm => wgpu::TextureFormat::Bc5RgSnorm,
        BcKind::Bc7 => wgpu::TextureFormat::Bc7RgbaUnorm,
    }
}

/// GPU form of one still-compressed BC layer: a single texture holding the whole
/// layer. A compressed stream cannot be sliced on a 4-texel block boundary, so
/// there is no chunking — the caller only keeps BC bytes within the texture
/// limit. The sampler stays linear.
fn build_bc_layer(
    bytes: &[u8],
    width: u32,
    height: u32,
    kind: crate::image_loader::BcKind,
    lut_view: &wgpu::TextureView,
    ctx: &RenderContext<'_>,
) -> Layer {
    let device = ctx.device;
    let queue = ctx.queue;
    let format = bc_texture_format(kind);
    let block_size = format
        .block_copy_size(None)
        .expect("BC texture format has a block size");
    let bytes_per_row = block_size * width.div_ceil(4);

    let linear = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("photon_linear_sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("photon_bc_texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: Default::default(),
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            rows_per_image: None,
            bytes_per_row: Some(bytes_per_row),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );

    let view = texture.create_view(&Default::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("photon_bc_bind_group"),
        layout: ctx.tile_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&linear),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(lut_view),
            },
        ],
    });

    // One tile spanning the whole layer, so tile-local uv equals image-global uv.
    let vertices = [
        Vertex {
            uv: [0.0, 0.0],
            tile_uv: [0.0, 0.0],
        },
        Vertex {
            uv: [1.0, 0.0],
            tile_uv: [1.0, 0.0],
        },
        Vertex {
            uv: [0.0, 1.0],
            tile_uv: [0.0, 1.0],
        },
        Vertex {
            uv: [1.0, 0.0],
            tile_uv: [1.0, 0.0],
        },
        Vertex {
            uv: [1.0, 1.0],
            tile_uv: [1.0, 1.0],
        },
        Vertex {
            uv: [0.0, 1.0],
            tile_uv: [0.0, 1.0],
        },
    ];
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("photon_bc_vertices"),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });

    Layer {
        tiles: vec![Tile {
            bind_group,
            vertex_buffer,
        }],
    }
}

/// The device-side context the loader worker needs to build a RenderImage.
#[derive(Clone, Copy)]
pub(crate) struct RenderContext<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) queue: &'a wgpu::Queue,
    pub(crate) tile_layout: &'a wgpu::BindGroupLayout,
    pub(crate) max_dim: u32,
}

/// Metadata for one image upload. The pixel frames travel separately because
/// they differ per frame/layer while these fields describe the whole image.
pub(crate) struct RenderImageSpec {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) is_cubemap: bool,
    pub(crate) format: crate::image_loader::DecodedFormat,
    pub(crate) color_space: crate::image_loader::ColorSpace,
    /// Display LUT for a profile-carrying 8-bit sRGB source.
    pub(crate) icc_lut: Option<Vec<u8>>,
    /// Animation metadata carried through from the decoder.
    pub(crate) animation: Option<crate::image_loader::AnimationInfo>,
}

/// Uploads frames against one LUT texture. The loader worker keeps one alive
/// for a whole animation session, so every fetched window shares the same LUT;
/// the non-streaming path uses it once.
pub(crate) struct FrameUploader {
    device: wgpu::Device,
    queue: wgpu::Queue,
    tile_layout: wgpu::BindGroupLayout,
    max_dim: u32,
    width: u32,
    height: u32,
    format: crate::image_loader::DecodedFormat,
    lut_view: wgpu::TextureView,
    has_profile: bool,
}

impl FrameUploader {
    pub(crate) fn new(
        ctx: &RenderContext<'_>,
        width: u32,
        height: u32,
        format: crate::image_loader::DecodedFormat,
        icc_lut: Option<&[u8]>,
    ) -> Self {
        // Every tile binds a 3D LUT, so a no-profile image gets the identity cube.
        let identity = crate::app::icc::identity_lut();
        let (lut_bytes, lut_grid) = match icc_lut {
            Some(bytes) => (bytes, crate::app::icc::LUT_GRID),
            None => (identity.as_slice(), crate::app::icc::IDENTITY_GRID),
        };
        let lut_texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("photon_icc_lut"),
            size: wgpu::Extent3d {
                width: lut_grid,
                height: lut_grid,
                depth_or_array_layers: lut_grid,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &lut_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: Default::default(),
            },
            lut_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(lut_grid * 4),
                rows_per_image: Some(lut_grid),
            },
            wgpu::Extent3d {
                width: lut_grid,
                height: lut_grid,
                depth_or_array_layers: lut_grid,
            },
        );
        let lut_view = lut_texture.create_view(&Default::default());
        Self {
            device: ctx.device.clone(),
            queue: ctx.queue.clone(),
            tile_layout: ctx.tile_layout.clone(),
            max_dim: ctx.max_dim,
            width,
            height,
            format,
            lut_view,
            has_profile: icc_lut.is_some(),
        }
    }

    pub(crate) fn has_profile(&self) -> bool {
        self.has_profile
    }

    /// Upload one frame's layers.
    pub(crate) fn build_frame(&self, frame: &crate::image_loader::Frame) -> Arc<RenderFrame> {
        let ctx = RenderContext {
            device: &self.device,
            queue: &self.queue,
            tile_layout: &self.tile_layout,
            max_dim: self.max_dim,
        };
        let layers = frame
            .layers
            .iter()
            .map(|bytes| match self.format {
                crate::image_loader::DecodedFormat::Rgba8 => build_layer(
                    bytes,
                    self.width,
                    self.height,
                    wgpu::TextureFormat::Rgba8Unorm,
                    4,
                    &self.lut_view,
                    &ctx,
                ),
                crate::image_loader::DecodedFormat::Float16 => build_layer(
                    bytes,
                    self.width,
                    self.height,
                    wgpu::TextureFormat::Rgba16Float,
                    8,
                    &self.lut_view,
                    &ctx,
                ),
                crate::image_loader::DecodedFormat::Bc(kind) => {
                    build_bc_layer(bytes, self.width, self.height, kind, &self.lut_view, &ctx)
                }
            })
            .collect();
        Arc::new(RenderFrame {
            layers,
            delay: frame.delay,
        })
    }
}

/// Build the GPU-resident form of a decoded image (all frames and layers,
/// chunked as needed). Borrows the decoded bytes so the caller can keep them
/// for copy/save without a full clone. Called by the loader worker for
/// stills, preloads and pasted images; the active animation path streams.
pub(crate) fn build_render_image(
    ctx: &RenderContext<'_>,
    frames: &[crate::image_loader::Frame],
    spec: RenderImageSpec,
) -> RenderImage {
    let RenderImageSpec {
        width,
        height,
        is_cubemap,
        format,
        color_space,
        icc_lut,
        animation,
    } = spec;
    let hdr = matches!(format, crate::image_loader::DecodedFormat::Float16);
    let uploader = FrameUploader::new(ctx, width, height, format, icc_lut.as_deref());
    let frames = frames
        .iter()
        .map(|frame| uploader.build_frame(frame))
        .collect();
    RenderImage {
        width,
        height,
        is_cubemap,
        color_space,
        hdr,
        has_profile: uploader.has_profile(),
        icc_lut,
        frames,
        animation,
        window_start: 0,
    }
}

/// Per-frame callback: `prepare` writes the frame uniform, `paint` draws the
/// displayed layer's tiles.
pub(crate) struct DrawImageCallback {
    pub(crate) image: Arc<RenderImage>,
    pub(crate) frame: usize,
    pub(crate) layer: usize,
    pub(crate) sharp: bool,
    pub(crate) tint: [f32; 4],
    /// On-screen rect of the whole image, in egui points.
    pub(crate) rect_points: egui::Rect,
    /// Exposure in EV for HDR sources.
    pub(crate) exposure: f32,
    /// The Preferences option; the image must also carry a profile.
    pub(crate) apply_icc: bool,
    /// The View toggle: draw the image opaque whatever its alpha channel says.
    pub(crate) alpha_opaque: bool,
    /// True when the swapchain target carries linear light (scRGB).
    pub(crate) linear_target: bool,
    /// SDR reference white in nits from the display, or the fallback.
    pub(crate) sdr_white_nits: f32,
    /// Highlight headroom above SDR white.
    pub(crate) hdr_headroom: f32,
    /// SDR-white-relative linear -> surface units (scRGB 80-nit scale).
    pub(crate) linear_white_scale: f32,
    /// True when the source is linear scRGB (1.0 = 80 nits).
    pub(crate) scrgb_source: bool,
    /// SDR tonemap curve: 0 Reinhard, 1 ACES, 2 Hable.
    pub(crate) tonemap_mode: f32,
    uniform_slot: Mutex<Option<wgpu::BindGroup>>,
}

impl DrawImageCallback {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        image: Arc<RenderImage>,
        frame: usize,
        layer: usize,
        sharp: bool,
        tint: [f32; 4],
        rect_points: egui::Rect,
        exposure: f32,
        apply_icc: bool,
        alpha_opaque: bool,
        linear_target: bool,
        sdr_white_nits: f32,
        hdr_headroom: f32,
        linear_white_scale: f32,
        scrgb_source: bool,
        tonemap_mode: f32,
    ) -> Self {
        Self {
            image,
            frame,
            layer,
            sharp,
            tint,
            rect_points,
            exposure,
            apply_icc,
            alpha_opaque,
            linear_target,
            sdr_white_nits,
            hdr_headroom,
            linear_white_scale,
            scrgb_source,
            tonemap_mode,
            uniform_slot: Mutex::new(None),
        }
    }
}

impl egui_wgpu::CallbackTrait for DrawImageCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(state) = ImageRendererState::from_resources(resources) else {
            return Vec::new();
        };
        let state = state.as_ref();
        let ppp = screen_descriptor.pixels_per_point;
        let globals = Globals {
            viewport_px: [self.rect_points.min.x * ppp, self.rect_points.min.y * ppp],
            viewport_size_px: [
                self.rect_points.width() * ppp,
                self.rect_points.height() * ppp,
            ],
            screen_size_px: [
                screen_descriptor.size_in_pixels[0] as f32,
                screen_descriptor.size_in_pixels[1] as f32,
            ],
            supersample: 1.0,
            tap_k: 0.0,
            tint: self.tint,
            sharp: self.sharp as u8 as f32,
            linear_source: matches!(
                self.image.color_space,
                crate::image_loader::ColorSpace::Linear
                    | crate::image_loader::ColorSpace::Scrgb
            ) as u8 as f32,
            hdr_source: self.image.hdr as u8 as f32,
            exposure: self.exposure,
            icc: (self.apply_icc && self.image.has_profile) as u8 as f32,
            alpha_opaque: self.alpha_opaque as u8 as f32,
            pq_source: matches!(
                self.image.color_space,
                crate::image_loader::ColorSpace::Pq
            ) as u8 as f32,
            linear_target: self.linear_target as u8 as f32,
            sdr_white_nits: self.sdr_white_nits,
            hdr_headroom: self.hdr_headroom,
            linear_white_scale: self.linear_white_scale,
            scrgb_source: self.scrgb_source as u8 as f32,
            tonemap_mode: self.tonemap_mode,
            _pad: [0.0; 3],
        };
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("photon_frame_globals"),
            contents: bytemuck::bytes_of(&globals),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("photon_frame_globals_bind_group"),
            layout: &state.globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        *self.uniform_slot.lock().expect("uniform slot poisoned") = Some(bind_group);
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(state) = ImageRendererState::from_resources(resources) else {
            return;
        };
        let state = state.as_ref();
        let Some(buffer) = self
            .uniform_slot
            .lock()
            .expect("uniform slot poisoned")
            .take()
        else {
            return;
        };
        let Some(layer) = self
            .frame
            .checked_sub(self.image.window_start)
            .and_then(|local| self.image.frames.get(local))
            .and_then(|frame| frame.layers.get(self.layer))
        else {
            return;
        };

        // egui-wgpu sets the viewport to this callback's rect clamped to the
        // clip rect; override it to the full target so the image can overflow
        // the viewport when zoomed in (clipped by the scissor instead).
        render_pass.set_viewport(
            0.0,
            0.0,
            info.screen_size_px[0] as f32,
            info.screen_size_px[1] as f32,
            0.0,
            1.0,
        );
        render_pass.set_pipeline(&state.pipeline);
        render_pass.set_bind_group(1, &buffer, &[]);
        for tile in &layer.tiles {
            render_pass.set_bind_group(0, &tile.bind_group, &[]);
            render_pass.set_vertex_buffer(0, tile.vertex_buffer.slice(..));
            render_pass.draw(0..6, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_grid_single_tile_when_within_limit() {
        assert_eq!(chunk_grid(100, 50, 8192), vec![(0, 0, 100, 50)]);
    }

    #[test]
    fn chunk_grid_splits_oversized_into_row_major_tiles() {
        // 3-wide limit over 5x5: two columns, two rows (3+2, 3+2).
        assert_eq!(
            chunk_grid(5, 5, 3),
            vec![(0, 0, 3, 3), (3, 0, 2, 3), (0, 3, 3, 2), (3, 3, 2, 2)]
        );
    }

    #[test]
    fn chunk_grid_handles_exact_multiple() {
        assert_eq!(chunk_grid(4, 2, 2), vec![(0, 0, 2, 2), (2, 0, 2, 2)]);
    }

    #[test]
    fn vertex_has_image_and_tile_uv_attributes() {
        assert_eq!(std::mem::size_of::<Vertex>(), 16);
        assert_eq!(std::mem::offset_of!(Vertex, uv), 0);
        assert_eq!(std::mem::offset_of!(Vertex, tile_uv), 8);
    }

    #[test]
    fn globals_layout_has_no_implicit_padding() {
        assert_eq!(std::mem::size_of::<Globals>(), 112);
        assert_eq!(std::mem::offset_of!(Globals, supersample), 24);
        assert_eq!(std::mem::offset_of!(Globals, tap_k), 28);
        assert_eq!(std::mem::offset_of!(Globals, tint), 32);
        assert_eq!(std::mem::offset_of!(Globals, sharp), 48);
        assert_eq!(std::mem::offset_of!(Globals, linear_source), 52);
        assert_eq!(std::mem::offset_of!(Globals, hdr_source), 56);
        assert_eq!(std::mem::offset_of!(Globals, exposure), 60);
        assert_eq!(std::mem::offset_of!(Globals, icc), 64);
        assert_eq!(std::mem::offset_of!(Globals, alpha_opaque), 68);
        assert_eq!(std::mem::offset_of!(Globals, pq_source), 72);
        assert_eq!(std::mem::offset_of!(Globals, linear_target), 76);
        assert_eq!(std::mem::offset_of!(Globals, sdr_white_nits), 80);
        assert_eq!(std::mem::offset_of!(Globals, hdr_headroom), 84);
        assert_eq!(std::mem::offset_of!(Globals, linear_white_scale), 88);
        assert_eq!(std::mem::offset_of!(Globals, scrgb_source), 92);
        assert_eq!(std::mem::offset_of!(Globals, tonemap_mode), 96);
        let g = Globals {
            viewport_px: [1.0, 2.0],
            viewport_size_px: [3.0, 4.0],
            screen_size_px: [5.0, 6.0],
            supersample: 1.0,
            tap_k: 0.0,
            tint: [1.0; 4],
            sharp: 1.0,
            linear_source: 1.0,
            hdr_source: 1.0,
            exposure: 0.0,
            icc: 0.0,
            alpha_opaque: 0.0,
            pq_source: 0.0,
            linear_target: 0.0,
            sdr_white_nits: 203.0,
            hdr_headroom: 1.0,
            linear_white_scale: 1.0,
            scrgb_source: 0.0,
            tonemap_mode: 0.0,
            _pad: [0.0; 3],
        };
        assert_eq!(bytemuck::bytes_of(&g).len(), 112);
    }

    #[test]
    fn bc_texture_format_maps_to_non_srgb_variants() {
        use crate::image_loader::BcKind;
        assert_eq!(
            bc_texture_format(BcKind::Bc1),
            wgpu::TextureFormat::Bc1RgbaUnorm
        );
        assert_eq!(
            bc_texture_format(BcKind::Bc2),
            wgpu::TextureFormat::Bc2RgbaUnorm
        );
        assert_eq!(
            bc_texture_format(BcKind::Bc3),
            wgpu::TextureFormat::Bc3RgbaUnorm
        );
        assert_eq!(
            bc_texture_format(BcKind::Bc4Unorm),
            wgpu::TextureFormat::Bc4RUnorm
        );
        assert_eq!(
            bc_texture_format(BcKind::Bc4Snorm),
            wgpu::TextureFormat::Bc4RSnorm
        );
        assert_eq!(
            bc_texture_format(BcKind::Bc5Unorm),
            wgpu::TextureFormat::Bc5RgUnorm
        );
        assert_eq!(
            bc_texture_format(BcKind::Bc5Snorm),
            wgpu::TextureFormat::Bc5RgSnorm
        );
        assert_eq!(
            bc_texture_format(BcKind::Bc7),
            wgpu::TextureFormat::Bc7RgbaUnorm
        );
    }
}

/// Process-wide serialization for every test that creates a wgpu device.
/// Two devices created at once segfault some drivers — on Windows the whole
/// test process dies with STATUS_ACCESS_VIOLATION — so the headless GPU
/// harness here and the kittest render checks in `ui::render_checks` take
/// this one lock.
#[cfg(test)]
pub(crate) static GPU_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Headless GPU tests; each skips when no adapter is available.
#[cfg(test)]
mod gpu_tests {
    use super::*;
    use std::sync::MutexGuard;
    use std::time::Duration;

    /// Returns `None` (so the test skips) when no adapter/device is available.
    ///
    /// The guard travels with the device: it must live for the whole test, so
    /// one GPU test runs at a time in this process.
    fn headless_device() -> Option<(MutexGuard<'static, ()>, wgpu::Device, wgpu::Queue)> {
        let guard = GPU_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());

        let request = |force_fallback_adapter| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                force_fallback_adapter,
                compatible_surface: None,
                apply_limit_buckets: false,
            }))
        };
        let adapter = request(false).or_else(|_| request(true)).ok()?;

        // Request BC support only when the adapter has it, so the other GPU
        // tests still get a device and the BC test can skip cleanly.
        let mut required_features = wgpu::Features::empty();
        if adapter
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        {
            required_features |= wgpu::Features::TEXTURE_COMPRESSION_BC;
        }

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("photon_gpu_test_device"),
            required_features,
            required_limits: wgpu::Limits::downlevel_defaults(),
            ..Default::default()
        }))
        .ok()?;
        Some((guard, device, queue))
    }

    /// Offscreen draw knobs. Defaults are the original 4×4 draw, with the
    /// production supersampling path enabled.
    #[derive(Clone, Copy)]
    struct DrawParams {
        /// Square target side, in pixels (4, 8 or 16).
        size: u32,
        exposure: f32,
        sharp: bool,
        /// False forces the single-tap path (test-only uniform).
        supersample: bool,
        /// 0 = auto K, 2..=4 = forced K (test-only uniform).
        tap_k: u32,
        /// User setting: convert through the image's LUT when it has one.
        icc: bool,
        /// User setting: draw opaque, ignoring the source alpha.
        alpha_opaque: bool,
        /// Frame to draw (animation tests); layer 0 of that frame.
        frame: usize,
        /// Draw into a linear (scRGB) target; the shader writes linear values.
        linear_target: bool,
        /// SDR reference white used to scale PQ luminance.
        sdr_white_nits: f32,
        /// Highlight headroom above SDR white.
        hdr_headroom: f32,
        /// SDR-white-relative linear -> surface units.
        linear_white_scale: f32,
        /// The source is linear scRGB (1.0 = 80 nits).
        scrgb_source: bool,
        /// SDR tonemap curve: 0 Reinhard, 1 ACES, 2 Hable.
        tonemap_mode: f32,
    }

    impl Default for DrawParams {
        fn default() -> Self {
            Self {
                size: 4,
                exposure: 0.0,
                sharp: false,
                supersample: true,
                tap_k: 0,
                icc: false,
                alpha_opaque: false,
                frame: 0,
                linear_target: false,
                sdr_white_nits: 203.0,
                hdr_headroom: 1.0,
                linear_white_scale: 1.0,
                scrgb_source: false,
                tonemap_mode: 0.0,
            }
        }
    }

    /// One still frame for the upload helper.
    fn still_frame(layers: Vec<Vec<u8>>) -> crate::image_loader::Frame {
        crate::image_loader::Frame {
            layers,
            delay: None,
        }
    }

    /// Render `image`'s layer 0 into a square `Rgba8Unorm` target and return the
    /// tightly packed RGBA8 pixels. The image's own colour space and hdr flag
    /// drive the shader's source flags.
    fn draw_offscreen(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        state: &ImageRendererState,
        image: &RenderImage,
        params: DrawParams,
    ) -> Vec<u8> {
        let size = params.size;
        let exposure = params.exposure;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("photon_gpu_test_render_target"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());

        let globals = Globals {
            viewport_px: [0.0, 0.0],
            viewport_size_px: [size as f32, size as f32],
            screen_size_px: [size as f32, size as f32],
            supersample: params.supersample as u8 as f32,
            tap_k: params.tap_k as f32,
            tint: [1.0; 4],
            sharp: params.sharp as u8 as f32,
            linear_source: matches!(image.color_space, crate::image_loader::ColorSpace::Linear)
                as u8 as f32,
            hdr_source: image.hdr as u8 as f32,
            exposure,
            icc: (params.icc && image.has_profile) as u8 as f32,
            alpha_opaque: params.alpha_opaque as u8 as f32,
            pq_source: matches!(image.color_space, crate::image_loader::ColorSpace::Pq)
                as u8 as f32,
            linear_target: params.linear_target as u8 as f32,
            sdr_white_nits: params.sdr_white_nits,
            hdr_headroom: params.hdr_headroom,
            linear_white_scale: params.linear_white_scale,
            scrgb_source: params.scrgb_source as u8 as f32,
            tonemap_mode: params.tonemap_mode,
            _pad: [0.0; 3],
        };
        let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("photon_gpu_test_globals"),
            contents: bytemuck::bytes_of(&globals),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("photon_gpu_test_globals_bg"),
            layout: &state.globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buffer.as_entire_binding(),
            }],
        });

        // copy_texture_to_buffer requires a 256-aligned row pitch; pad, then
        // index with the aligned stride when reading pixels back.
        const ALIGNED_BPR: u32 = 256;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("photon_gpu_test_render_readback"),
            size: (ALIGNED_BPR * size) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("photon_gpu_test_render_encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("photon_gpu_test_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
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
            pass.set_pipeline(&state.pipeline);
            pass.set_bind_group(1, &globals_bind, &[]);
            let frame = &image.frames[params.frame];
            for tile in &frame.layers[0].tiles {
                pass.set_bind_group(0, &tile.bind_group, &[]);
                pass.set_vertex_buffer(0, tile.vertex_buffer.slice(..));
                pass.draw(0..6, 0..1);
            }
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: Default::default(),
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ALIGNED_BPR),
                    rows_per_image: Some(size),
                },
            },
            wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));

        let (tx, rx) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(20)),
            })
            .expect("device poll failed");
        rx.recv_timeout(Duration::from_secs(20))
            .expect("buffer mapping timed out")
            .expect("buffer mapping failed");

        let pixels = {
            let view = readback
                .slice(..)
                .get_mapped_range()
                .expect("mapped range available");
            view.to_vec()
        };
        readback.unmap();

        // Strip the aligned row pitch so callers index the packed image directly.
        let mut out = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let i = (y * ALIGNED_BPR + x * 4) as usize;
                let o = ((y * size + x) * 4) as usize;
                out[o..o + 4].copy_from_slice(&pixels[i..i + 4]);
            }
        }
        out
    }

    /// The draw picks the requested frame: frame 1 of a two-frame image draws
    /// its own pixels, not frame 0.
    #[test]
    fn frame_index_selects_the_drawn_frame() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping frame_index_selects_the_drawn_frame");
            return;
        };
        use crate::image_loader::{AnimationInfo, ColorSpace, DecodedFormat, Frame, LoopCount};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);
        let red: Vec<u8> = std::iter::repeat_n([255u8, 0, 0, 255], 16)
            .flatten()
            .collect();
        let green: Vec<u8> = std::iter::repeat_n([0u8, 255, 0, 255], 16)
            .flatten()
            .collect();
        let frames = vec![
            Frame {
                layers: vec![red],
                delay: Some(Duration::from_millis(100)),
            },
            Frame {
                layers: vec![green],
                delay: Some(Duration::from_millis(100)),
            },
        ];
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &frames,
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                format: DecodedFormat::Rgba8,
                color_space: ColorSpace::Srgb,
                icc_lut: None,
                animation: Some(AnimationInfo {
                    loop_count: LoopCount::Infinite,
                    truncated: false,
                    incomplete: false,
                    streaming: false,
                    total_frames: Some(2),
                }),
            },
        );
        assert_eq!(image.frame_count(), 2);
        assert!(image.is_animation());

        let pixels = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                frame: 1,
                ..Default::default()
            },
        );
        let got = [pixels[0], pixels[1], pixels[2], pixels[3]];
        assert!(
            got[1] > 200 && got[0] < 60,
            "frame 1 should draw green, got {got:?}"
        );
    }

    /// `image.wgsl` compiles and the pipeline builds on a live device.
    #[test]
    fn render_pipeline_builds_on_gpu() {
        let Some((_guard, device, _queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping render_pipeline_builds_on_gpu");
            return;
        };

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let _state = ImageRendererState::new(&device, wgpu::TextureFormat::Rgba8Unorm);
        let _ = device.poll(wgpu::PollType::Poll);
        let error = pollster::block_on(scope.pop());
        assert!(
            error.is_none(),
            "image.wgsl pipeline failed to build: {error:?}"
        );
    }

    /// Compute dispatch + read-back round-trip.
    #[test]
    fn trivial_compute_pass_runs() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping trivial_compute_pass_runs");
            return;
        };

        const COMPUTE_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> data: array<u32>;

@compute @workgroup_size(1)
fn main() {
    data[0] = 42u;
    data[1] = 7u;
    data[2] = 123456u;
    data[3] = 0u;
}
"#;

        let storage = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("photon_gpu_test_storage"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("photon_gpu_test_readback"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("photon_gpu_test_compute_shader"),
            source: wgpu::ShaderSource::Wgsl(COMPUTE_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("photon_gpu_test_compute_pipeline"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("photon_gpu_test_compute_bind_group"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: storage.as_entire_binding(),
            }],
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("photon_gpu_test_compute_encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("photon_gpu_test_compute_pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&storage, 0, &readback, 0, 16);
        queue.submit(Some(encoder.finish()));

        // Bound the GPU wait: poll with a timeout *and* a matching channel
        // timeout, so a stuck submission fails the test rather than hanging
        // the suite.
        let (tx, rx) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(20)),
            })
            .expect("device poll failed");
        rx.recv_timeout(Duration::from_secs(20))
            .expect("buffer mapping timed out")
            .expect("buffer mapping failed");

        let values = {
            let view = readback
                .slice(..)
                .get_mapped_range()
                .expect("mapped range available");
            bytemuck::pod_read_unaligned::<[u32; 4]>(&view[..16])
        };
        readback.unmap();

        assert_eq!(values, [42u32, 7, 123_456, 0]);
    }

    /// Draws a known image offscreen and reads the pixels back.
    #[test]
    fn render_pass_draws_pixels_offscreen() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping render_pass_draws_pixels_offscreen");
            return;
        };
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        // 2x2 source: red, green / blue, white.
        let rgba: Vec<u8> = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 2,
                height: 2,
                is_cubemap: false,
                animation: None,
                format: crate::image_loader::DecodedFormat::Rgba8,
                color_space: crate::image_loader::ColorSpace::Srgb,
                icc_lut: None,
            },
        );

        let pixels = draw_offscreen(&device, &queue, &state, &image, DrawParams::default());
        let px = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * 4 + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        // Top-left quadrant samples source texel (0,0) = red; bottom-right (1,1)
        // = white. If the pass drew nothing, everything stays the black clear.
        assert!(
            px(0, 0)[0] > 200 && px(0, 0)[1] < 60,
            "top-left should be red, got {:?}",
            px(0, 0)
        );
        assert!(
            px(3, 3)[0] > 200 && px(3, 3)[1] > 200 && px(3, 3)[2] > 200,
            "bottom-right should be white, got {:?}",
            px(3, 3)
        );
    }

    /// A profile LUT converts mid-grey only while the ICC flag is on; an image
    /// without a profile draws identically in both flag states.
    #[test]
    fn icc_lut_maps_profile_images_only() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping icc_lut_maps_profile_images_only");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };

        // 4x4 mid-grey (128) source.
        let grey: Vec<u8> = std::iter::repeat_n([128u8, 128, 128, 255], 16)
            .flatten()
            .collect();
        let lut = crate::app::icc::build_lut_from_profile(&crate::app::icc::linear_gamma_profile())
            .expect("linear-gamma LUT");

        let profiled = build_render_image(
            &ctx,
            &[still_frame(vec![grey])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Rgba8,
                color_space: ColorSpace::Srgb,
                icc_lut: Some(lut),
            },
        );
        assert!(profiled.has_profile);
        assert_eq!(
            profiled.icc_lut.as_ref().map(Vec::len),
            Some((crate::app::icc::LUT_GRID.pow(3) * 4) as usize)
        );

        let centre = |pixels: &[u8]| -> [u8; 4] {
            // 1:1 draw; pixel (2,2) sits on a source texel centre.
            let i = ((2 * 4 + 2) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        let off = draw_offscreen(
            &device,
            &queue,
            &state,
            &profiled,
            DrawParams {
                icc: false,
                ..Default::default()
            },
        );
        let on = draw_offscreen(
            &device,
            &queue,
            &state,
            &profiled,
            DrawParams {
                icc: true,
                ..Default::default()
            },
        );
        let c_off = centre(&off);
        let c_on = centre(&on);
        eprintln!("ICC mid-grey: off {c_off:?}, on {c_on:?}");
        assert!(
            (c_off[0] as i32 - 128).abs() <= 2,
            "ICC off should draw the stored grey, got {c_off:?}"
        );
        assert!(
            c_on[0] as i32 >= c_off[0] as i32 + 40,
            "ICC on should brighten mid-grey: off {c_off:?}, on {c_on:?}"
        );
        assert!(
            (c_on[0] as i32 - 188).abs() <= 4,
            "linear-gamma mid-grey should map near sRGB 188, got {c_on:?}"
        );

        // No profile: the identity cube is bound, the flag stays off.
        let plain = build_render_image(
            &ctx,
            &[still_frame(vec![
                std::iter::repeat_n([128u8, 128, 128, 255], 16)
                    .flatten()
                    .collect(),
            ])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Rgba8,
                color_space: ColorSpace::Srgb,
                icc_lut: None,
            },
        );
        assert!(!plain.has_profile);
        let plain_off = draw_offscreen(
            &device,
            &queue,
            &state,
            &plain,
            DrawParams {
                icc: false,
                ..Default::default()
            },
        );
        let plain_on = draw_offscreen(
            &device,
            &queue,
            &state,
            &plain,
            DrawParams {
                icc: true,
                ..Default::default()
            },
        );
        assert_eq!(
            plain_off, plain_on,
            "a no-profile image must not change with the ICC setting"
        );
    }

    /// The transparency toggle: a half-transparent source draws as itself at
    /// full strength when the flag is on, and blends with the cleared target
    /// when it is off.
    #[test]
    fn alpha_is_forced_opaque_when_the_flag_is_set() {
        let Some((_guard, device, queue)) = headless_device() else {
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};
        let state = ImageRendererState::new(&device, wgpu::TextureFormat::Rgba8Unorm);
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        // Alpha 128 over the pass's black clear: the blend halves the colour
        // unless the flag overrides the alpha.
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![
                std::iter::repeat_n([200u8, 100, 50, 128], 16)
                    .flatten()
                    .collect(),
            ])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Rgba8,
                color_space: ColorSpace::Srgb,
                icc_lut: None,
            },
        );
        let off = draw_offscreen(&device, &queue, &state, &image, DrawParams::default());
        let on = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                alpha_opaque: true,
                ..Default::default()
            },
        );
        let centre = |pixels: &[u8]| -> [u8; 4] {
            let i = ((2 * 4 + 2) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        let c_off = centre(&off);
        let c_on = centre(&on);
        eprintln!("alpha override: off {c_off:?}, on {c_on:?}");
        for (channel, half) in [(0, 100), (1, 50), (2, 25)] {
            assert!(
                (c_off[channel] as i32 - half).abs() <= 3,
                "off: channel {channel} should be the half-alpha blend, got {c_off:?}"
            );
        }
        assert_eq!(
            &c_on[..3],
            &[200, 100, 50],
            "on: the flag must draw the source colour at full strength"
        );
        assert_eq!(c_on[3], 255, "the flag forces alpha to 255");
    }

    /// A chunked image reassembles in image space: each tile's quad carries an
    /// image-global uv for its screen position and a tile-local uv for
    /// sampling, so every quadrant lands in its own screen region.
    #[test]
    fn chunked_image_quadrants_land_in_place() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping chunked_image_quadrants_land_in_place");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        const RED: [u8; 4] = [255, 0, 0, 255];
        const GREEN: [u8; 4] = [0, 255, 0, 255];
        const BLUE: [u8; 4] = [0, 0, 255, 255];
        const WHITE: [u8; 4] = [255, 255, 255, 255];

        // 4x4 with 2x2 quadrants. max_dim 3 yields tiles of 3+1 per side,
        // whose edges cut through the quadrants, so a global-uv sample shows a
        // scaled sub-region of each tile instead of the correct quadrant.
        let mut rgba = Vec::with_capacity(4 * 4 * 4);
        for y in 0..4u32 {
            for x in 0..4u32 {
                rgba.extend_from_slice(match (x < 2, y < 2) {
                    (true, true) => &RED,
                    (false, true) => &GREEN,
                    (true, false) => &BLUE,
                    (false, false) => &WHITE,
                });
            }
        }

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 3,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Rgba8,
                color_space: ColorSpace::Srgb,
                icc_lut: None,
            },
        );
        assert_eq!(
            image.frames[0].layers[0].tiles.len(),
            4,
            "max_dim 3 must split the 4x4 image into four tiles"
        );

        // 1:1 draw: each output pixel samples one source texel at its centre.
        let pixels = draw_offscreen(&device, &queue, &state, &image, DrawParams::default());
        for y in 0..4u32 {
            for x in 0..4u32 {
                let want = match (x < 2, y < 2) {
                    (true, true) => RED,
                    (false, true) => GREEN,
                    (true, false) => BLUE,
                    (false, false) => WHITE,
                };
                let i = ((y * 4 + x) * 4) as usize;
                let got = [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]];
                for ch in 0..4 {
                    assert!(
                        (got[ch] as i32 - want[ch] as i32).abs() <= 8,
                        "pixel ({x},{y}) channel {ch}: got {got:?}, want {want:?} \
                         (a tile sampled a sub-region of itself)"
                    );
                }
            }
        }
    }

    /// A BC1 layer uploads to a compressed texture and decodes to red.
    #[test]
    fn bc1_texture_uploads_and_samples() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping bc1_texture_uploads_and_samples");
            return;
        };
        if !device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        {
            eprintln!("no BC texture support; skipping bc1_texture_uploads_and_samples");
            return;
        }
        use crate::image_loader::{BcKind, ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        // One 4x4 BC1 block: color0 = 0xF800 (red), color1 = 0x0000, all index
        // bits 0, so every texel decodes to pure red.
        let block: Vec<u8> = vec![0x00, 0xF8, 0x00, 0x00, 0, 0, 0, 0];
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![block])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Bc(BcKind::Bc1),
                color_space: ColorSpace::Linear,
                icc_lut: None,
            },
        );

        let pixels = draw_offscreen(&device, &queue, &state, &image, DrawParams::default());
        let px = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * 4 + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        let c = px(1, 1);
        assert!(
            c[0] > 200 && c[1] < 60 && c[2] < 60,
            "BC1 texel should be red, got {c:?}"
        );
    }

    /// A float16 (HDR) source runs the Reinhard tonemap and responds to exposure.
    #[test]
    fn float16_texture_is_tonemapped_and_exposed() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping float16_texture_is_tonemapped_and_exposed");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        // 4x4 Rgba16Float, every texel RGB = 4.0, A = 1.0 (packed little-endian).
        let mut rgba = Vec::new();
        for _ in 0..16 {
            for c in [4.0f32, 4.0, 4.0, 1.0] {
                rgba.extend_from_slice(&half::f16::from_f32(c).to_le_bytes());
            }
        }
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Linear,
                icc_lut: None,
            },
        );

        let top_left = |pixels: &[u8]| -> [u8; 4] { [pixels[0], pixels[1], pixels[2], pixels[3]] };

        // 0 EV: 4.0 -> reinhard 0.8 -> gamma ~0.9063 -> ~231.
        let base = draw_offscreen(&device, &queue, &state, &image, DrawParams::default());
        let c0 = top_left(&base);
        for ch in 0..3 {
            assert!(
                (c0[ch] as i32 - 231).abs() <= 3,
                "exposure 0 channel {ch} expected ~231, got {c0:?}"
            );
        }
        assert!(
            (c0[3] as i32 - 255).abs() <= 3,
            "alpha expected ~255, got {c0:?}"
        );

        // 1 EV doubles the linear value -> 8/9 -> gamma ~0.9495 -> ~242, brighter.
        let bright = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                exposure: 1.0,
                ..Default::default()
            },
        );
        let c1 = top_left(&bright);
        for ch in 0..3 {
            assert!(
                (c1[ch] as i32 - 242).abs() <= 3,
                "exposure 1 channel {ch} expected ~242, got {c1:?}"
            );
            assert!(
                c1[ch] > c0[ch],
                "exposure 1 should be brighter on channel {ch}: {c0:?} vs {c1:?}"
            );
        }
    }

    #[test]
    fn linear_target_writes_linear_light() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping linear_target_writes_linear_light");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        // 4x4 Rgba16Float, every texel RGB = 0.5 linear, A = 1.0.
        let mut rgba = Vec::new();
        for _ in 0..16 {
            for c in [0.5f32, 0.5, 0.5, 1.0] {
                rgba.extend_from_slice(&half::f16::from_f32(c).to_le_bytes());
            }
        }
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Linear,
                icc_lut: None,
            },
        );

        // The SDR path tonemaps 0.5 -> 0.333 and gamma-encodes it (~156).
        let sdr = draw_offscreen(&device, &queue, &state, &image, DrawParams::default());
        assert!(
            (sdr[0] as i32 - 156).abs() <= 4,
            "SDR path expected ~156, got {}",
            sdr[0]
        );

        // The linear target writes 0.5 directly (an Rgba8Unorm target stores
        // the value linearly, so 127.5 rounds to 128).
        let linear = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                linear_target: true,
                ..Default::default()
            },
        );
        assert!(
            (linear[0] as i32 - 128).abs() <= 2,
            "linear target expected ~128, got {}",
            linear[0]
        );
    }

    #[test]
    fn pq_source_decodes_to_linear_nits() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping pq_source_decodes_to_linear_nits");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        // PQ code for 100 nits (OETF(100/10000) ~= 0.5081), BT.2020.
        let code = 0.508_1f32;
        let mut rgba = Vec::new();
        for _ in 0..16 {
            for c in [code, code, code, 1.0] {
                rgba.extend_from_slice(&half::f16::from_f32(c).to_le_bytes());
            }
        }
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Pq,
                icc_lut: None,
            },
        );

        // 100 nits against a 203-nit SDR white is 0.4926 linear; an Rgba8Unorm
        // target stores it linearly, so ~126.
        let linear = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                linear_target: true,
                ..Default::default()
            },
        );
        assert!(
            (linear[0] as i32 - 126).abs() <= 3,
            "PQ linear target expected ~126, got {}",
            linear[0]
        );

        // The SDR path Reinhards it: 0.4926/1.4926 -> gamma -> ~156.
        let sdr = draw_offscreen(&device, &queue, &state, &image, DrawParams::default());
        assert!(
            (sdr[0] as i32 - 156).abs() <= 5,
            "PQ SDR path expected ~156, got {}",
            sdr[0]
        );
    }

    #[test]
    fn pq_source_desaturates_to_bt709_gamut() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping pq_source_desaturates_to_bt709_gamut");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        // BT.2020 green at 100 nits: only the green channel is coded.
        let code = 0.508_1f32;
        let mut rgba = Vec::new();
        for _ in 0..16 {
            for c in [0.0, code, 0.0, 1.0] {
                rgba.extend_from_slice(&half::f16::from_f32(c).to_le_bytes());
            }
        }
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Pq,
                icc_lut: None,
            },
        );
        let linear = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                linear_target: true,
                ..Default::default()
            },
        );
        // Raw BT.709 conversion puts green at ~142/255 with negative red and
        // blue. Desaturation keeps luminance and mixes toward it: ~116 green
        // and ~33 blue, with red at zero.
        assert!(
            (100..140).contains(&linear[1]),
            "gamut-mapped green expected below the raw 142, got {}",
            linear[1]
        );
        assert!(
            linear[0] < 10,
            "red should be in gamut, got {}",
            linear[0]
        );
        assert!(
            (10..60).contains(&linear[2]),
            "desaturation should lift blue off zero, got {}",
            linear[2]
        );
    }

    #[test]
    fn linear_white_scale_maps_sdr_white_to_the_surface() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping linear_white_scale_maps_sdr_white_to_the_surface");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);
        let mut rgba = Vec::new();
        for _ in 0..16 {
            for c in [0.25f32, 0.25, 0.25, 1.0] {
                rgba.extend_from_slice(&half::f16::from_f32(c).to_le_bytes());
            }
        }
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Linear,
                icc_lut: None,
            },
        );

        // 0.25 linear at 1.0 scale is 64; at a 2.0 scRGB scale it is 128.
        let unit = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                linear_target: true,
                ..Default::default()
            },
        );
        assert!(
            (unit[0] as i32 - 64).abs() <= 2,
            "unit scale expected ~64, got {}",
            unit[0]
        );
        let scaled = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                linear_target: true,
                linear_white_scale: 2.0,
                ..Default::default()
            },
        );
        assert!(
            (scaled[0] as i32 - 128).abs() <= 2,
            "2x scale expected ~128, got {}",
            scaled[0]
        );
    }

    #[test]
    fn scrgb_source_maps_the_80_nit_reference_for_sdr_output() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping scrgb_source_maps_the_80_nit_reference_for_sdr_output");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);
        let mut rgba = Vec::new();
        for _ in 0..16 {
            for c in [0.25f32, 0.25, 0.25, 1.0] {
                rgba.extend_from_slice(&half::f16::from_f32(c).to_le_bytes());
            }
        }
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Scrgb,
                icc_lut: None,
            },
        );

        // 0.25 scRGB = 20 nits. SDR fallback maps to 203/80 * 0.25 = 0.634,
        // then Reinhard + gamma -> ~167.
        let pixels = draw_offscreen(
            &device,
            &queue,
            &state,
            &image,
            DrawParams {
                scrgb_source: true,
                ..Default::default()
            },
        );
        assert!(
            (pixels[0] as i32 - 167).abs() <= 4,
            "scRGB SDR fallback expected ~167, got {}",
            pixels[0]
        );
    }

    #[test]
    fn live_hdr_state_refreshes_scale_and_restart_flag() {
        let live = egui_wgpu::LiveHdrState::new(203.0, 1.0, false);
        assert!(!live.restart_needed());
        assert!(live.update(423.0, 2.387, true));
        assert!((live.sdr_white_nits() - 423.0).abs() < 0.01);
        assert!((live.headroom() - 2.387).abs() < 0.001);
        let expected = if cfg!(windows) { 423.0 / 80.0 } else { 1.0 };
        assert!((live.white_scale() - expected).abs() < 0.001);
        assert!(live.restart_needed());
        assert!(!live.update(423.0, 2.387, true));
    }

    #[test]
    fn tonemap_modes_differ_on_the_sdr_path() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!("no GPU adapter; skipping tonemap_modes_differ_on_the_sdr_path");
            return;
        };
        use crate::image_loader::{ColorSpace, DecodedFormat};

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);
        let mut rgba = Vec::new();
        for _ in 0..16 {
            for c in [0.5f32, 0.5, 0.5, 1.0] {
                rgba.extend_from_slice(&half::f16::from_f32(c).to_le_bytes());
            }
        }
        let ctx = RenderContext {
            device: &device,
            queue: &queue,
            tile_layout: &state.tile_layout,
            max_dim: 64,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: 4,
                height: 4,
                is_cubemap: false,
                animation: None,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Linear,
                icc_lut: None,
            },
        );
        let draw = |mode: f32| {
            draw_offscreen(
                &device,
                &queue,
                &state,
                &image,
                DrawParams {
                    tonemap_mode: mode,
                    ..Default::default()
                },
            )[0]
        };
        let reinhard = draw(0.0);
        let aces = draw(1.0);
        let hable = draw(2.0);
        assert!(
            (reinhard as i32 - aces as i32).abs() > 4,
            "Reinhard {reinhard} and ACES {aces} should differ"
        );
        assert!(
            (reinhard as i32 - hable as i32).abs() > 4,
            "Reinhard {reinhard} and Hable {hable} should differ"
        );
    }

    /// `(mean, std_dev)` of the red channel, in 0..=255 units. The test
    /// patterns are greyscale, so red is the luma.
    fn grey_stats(pixels: &[u8]) -> (f64, f64) {
        let vals: Vec<f64> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0] as f64)
            .collect();
        let n = vals.len() as f64;
        let mean = vals.iter().sum::<f64>() / n;
        let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
        (mean, var.sqrt())
    }

    /// Greyscale checkerboard with `cell`-pixel squares.
    fn checkerboard(size: u32, cell: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((size * size * 4) as usize);
        for y in 0..size {
            for x in 0..size {
                let v = if ((x / cell) + (y / cell)).is_multiple_of(2) {
                    255u8
                } else {
                    0u8
                };
                out.extend_from_slice(&[v, v, v, 255]);
            }
        }
        out
    }

    /// Greyscale vertical stripes, `period / 2` pixels on and off.
    fn stripes(size: u32, period: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((size * size * 4) as usize);
        for _y in 0..size {
            for x in 0..size {
                let v = if x % period < period / 2 { 255u8 } else { 0u8 };
                out.extend_from_slice(&[v, v, v, 255]);
            }
        }
        out
    }

    fn render_grey(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        state: &ImageRendererState,
        rgba: Vec<u8>,
        size: u32,
        out_size: u32,
        params: DrawParams,
    ) -> Vec<u8> {
        let ctx = RenderContext {
            device,
            queue,
            tile_layout: &state.tile_layout,
            max_dim: 128,
        };
        let image = build_render_image(
            &ctx,
            &[still_frame(vec![rgba])],
            RenderImageSpec {
                width: size,
                height: size,
                is_cubemap: false,
                animation: None,
                format: crate::image_loader::DecodedFormat::Rgba8,
                color_space: crate::image_loader::ColorSpace::Srgb,
                icc_lut: None,
            },
        );
        draw_offscreen(
            device,
            queue,
            state,
            &image,
            DrawParams {
                size: out_size,
                ..params
            },
        )
    }

    /// A 1px checkerboard minified 9x: the single bilinear tap alternates
    /// black/white, while the supersampled tiers average across the footprint.
    /// Integer 8x would land on a black/white-balanced phase and hide the moiré.
    #[test]
    fn minified_checkerboard_supersampling_reduces_variance() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!(
                "no GPU adapter; skipping minified_checkerboard_supersampling_reduces_variance"
            );
            return;
        };
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        let src = checkerboard(72, 1);
        let draw = |supersample: bool, tap_k: u32| {
            render_grey(
                &device,
                &queue,
                &state,
                src.clone(),
                72,
                8,
                DrawParams {
                    size: 8,
                    supersample,
                    tap_k,
                    ..Default::default()
                },
            )
        };

        let single = grey_stats(&draw(false, 0));
        let k2 = grey_stats(&draw(true, 2));
        let k3 = grey_stats(&draw(true, 3));
        let k4 = grey_stats(&draw(true, 4));
        let auto = grey_stats(&draw(true, 0));
        eprintln!(
            "checkerboard 72->8: single std={:.2} mean={:.2}; K2 std={:.2} mean={:.2}; \
             K3 std={:.2} mean={:.2}; K4 std={:.2} mean={:.2}; auto std={:.2} mean={:.2}",
            single.1, single.0, k2.1, k2.0, k3.1, k3.0, k4.1, k4.0, auto.1, auto.0
        );

        // The single tap is deep in moiré (samples land on 0 or 255).
        assert!(
            single.1 > 100.0,
            "single tap should show strong moiré, std={:.2}",
            single.1
        );
        // Any supersampled tier cuts the variance sharply. K=3 is the best
        // tier at 9x; K=2/K=4 still improve because the tap phases spread.
        assert!(
            auto.1 < single.1 * 0.4,
            "auto ({auto:?}) should cut std well below single ({single:?})"
        );
        assert!(
            k2.1 < single.1 * 0.5,
            "K=2 ({k2:?}) should cut std below single ({single:?})"
        );
        assert!(
            k3.1 < single.1 * 0.15,
            "K=3 ({k3:?}) should cut std far below single ({single:?})"
        );
        assert!(
            k4.1 < single.1 * 0.4,
            "K=4 ({k4:?}) should cut std below single ({single:?})"
        );
    }

    /// A black/white striped pattern has an analytic linear average of 0.5,
    /// i.e. sRGB ~188. Supersampling must average in linear space and land
    /// near that value, unlike the single tap (moiré between 0 and 255).
    #[test]
    fn minified_stripes_supersampling_lands_near_linear_average() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!(
                "no GPU adapter; skipping minified_stripes_supersampling_lands_near_linear_average"
            );
            return;
        };
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        let src = stripes(72, 8);
        let draw = |supersample: bool| {
            render_grey(
                &device,
                &queue,
                &state,
                src.clone(),
                72,
                8,
                DrawParams {
                    size: 8,
                    supersample,
                    ..Default::default()
                },
            )
        };

        let single = grey_stats(&draw(false));
        let auto = grey_stats(&draw(true));
        // sRGB(linear 0.5) = 187.5; the article's Gamma Color Space note.
        let analytic = 187.5;
        eprintln!(
            "stripes 72->8: single mean={:.2} std={:.2}; auto mean={:.2} std={:.2}; target={:.1}",
            single.0, single.1, auto.0, auto.1, analytic
        );

        assert!(
            auto.1 < single.1 * 0.3,
            "supersampling should cut stripe moiré: auto {:?} vs single {:?}",
            auto,
            single
        );
        assert!(
            (auto.0 - analytic).abs() < (single.0 - analytic).abs() * 0.5,
            "supersampled mean {:.2} should be closer to the linear average {:.1} than {:.2}",
            auto.0,
            analytic,
            single.0
        );
        // Averaging gamma-encoded bytes would give 127.5, not ~188.
        assert!(
            auto.0 > 160.0,
            "average should happen in linear space, got mean={:.2}",
            auto.0
        );
    }

    /// At magnification the sharp path snaps to exact texels, and the
    /// supersampling switch must not change it. The 1:1 fade guard also keeps
    /// the output pixel-identical when the switch is flipped.
    #[test]
    fn magnified_sharp_path_is_exact_and_supersample_independent() {
        let Some((_guard, device, queue)) = headless_device() else {
            eprintln!(
                "no GPU adapter; skipping magnified_sharp_path_is_exact_and_supersample_independent"
            );
            return;
        };
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let state = ImageRendererState::new(&device, format);

        // 4x4 with a distinct opaque colour per texel.
        let mut rgba = Vec::new();
        for y in 0..4u32 {
            for x in 0..4u32 {
                rgba.extend_from_slice(&[
                    (x * 64) as u8,
                    (y * 64) as u8,
                    ((x + y) * 32) as u8,
                    255,
                ]);
            }
        }

        let draw = |out_size: u32, supersample: bool| {
            render_grey(
                &device,
                &queue,
                &state,
                rgba.clone(),
                4,
                out_size,
                DrawParams {
                    size: out_size,
                    sharp: true,
                    supersample,
                    ..Default::default()
                },
            )
        };

        // 4x magnification: every 4x4 output block is one source texel.
        let with_ss = draw(16, true);
        let without_ss = draw(16, false);
        assert_eq!(
            with_ss, without_ss,
            "the supersampling switch must not change the magnified sharp path"
        );
        for oy in 0..16u32 {
            for ox in 0..16u32 {
                let sx = ox / 4;
                let sy = oy / 4;
                let i = ((oy * 16 + ox) * 4) as usize;
                let got = [with_ss[i], with_ss[i + 1], with_ss[i + 2], with_ss[i + 3]];
                let want = [
                    (sx * 64) as u8,
                    (sy * 64) as u8,
                    ((sx + sy) * 32) as u8,
                    255,
                ];
                for ch in 0..4 {
                    assert!(
                        (got[ch] as i32 - want[ch] as i32).abs() <= 1,
                        "pixel ({ox},{oy}) channel {ch}: got {got:?}, want {want:?}"
                    );
                }
            }
        }

        // 1:1: the fade guard zeroes the tap offsets, so the switch is inert.
        assert_eq!(
            draw(4, true),
            draw(4, false),
            "the 1:1 guard should make supersampling a no-op"
        );
    }
}
