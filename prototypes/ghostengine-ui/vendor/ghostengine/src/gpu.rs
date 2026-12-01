//! Optional WGPU initialization for GhostEngine's hardware-accelerated renderer.
//!
//! This module deliberately exposes GhostEngine-owned configuration and
//! adapter metadata rather than WGPU types. WGPU remains an implementation
//! detail of the GPU backend.

use std::fmt;

/// Preference used when selecting a compatible graphics adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GpuPowerPreference {
    /// Prefer a high-performance adapter, typically a discrete GPU.
    #[default]
    HighPerformance,
    /// Prefer an adapter with lower power consumption, typically an integrated GPU.
    LowPower,
}

/// Options used to initialize the GPU backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GpuRequestOptions {
    /// Adapter selection preference.
    pub power_preference: GpuPowerPreference,
    /// Whether to request a software/fallback adapter instead of a hardware adapter.
    pub force_fallback_adapter: bool,
}

/// Basic adapter information that does not expose WGPU types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuAdapterInfo {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
    pub backend: String,
}

impl From<wgpu::AdapterInfo> for GpuAdapterInfo {
    fn from(info: wgpu::AdapterInfo) -> Self {
        Self {
            name: info.name,
            vendor: info.vendor,
            device: info.device,
            device_type: format!("{:?}", info.device_type),
            driver: info.driver,
            driver_info: info.driver_info,
            backend: format!("{:?}", info.backend),
        }
    }
}

/// Errors that can occur while initializing the GPU backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuInitError {
    AdapterUnavailable(String),
    DeviceRequestFailed(String),
}

impl fmt::Display for GpuInitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AdapterUnavailable(reason) => {
                write!(
                    formatter,
                    "no compatible GPU adapter is available: {reason}"
                )
            }
            Self::DeviceRequestFailed(reason) => {
                write!(formatter, "could not create the GPU device: {reason}")
            }
        }
    }
}

impl std::error::Error for GpuInitError {}

/// Initialized WGPU context owned by GhostEngine.
///
/// The context establishes communication with an adapter and owns its device
/// and queue. GPU resources and pipelines are created from this context;
/// DisplayList rendering currently supports a defined subset of 2D commands.
pub struct GpuContext {
    // Keep the instance and adapter alive for the lifetime of the context.
    _instance: wgpu::Instance,
    _adapter: wgpu::Adapter,
    _device: wgpu::Device,
    _queue: wgpu::Queue,
    adapter_info: GpuAdapterInfo,
}

impl GpuContext {
    /// Requests a compatible adapter and initializes its device and queue.
    ///
    /// This is asynchronous because adapter discovery and device creation are
    /// provided by WGPU as asynchronous operations. The caller chooses the
    /// async runtime or executor.
    pub async fn request(options: GpuRequestOptions) -> Result<Self, GpuInitError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let power_preference = match options.power_preference {
            GpuPowerPreference::HighPerformance => wgpu::PowerPreference::HighPerformance,
            GpuPowerPreference::LowPower => wgpu::PowerPreference::LowPower,
        };

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference,
                compatible_surface: None,
                force_fallback_adapter: options.force_fallback_adapter,
            })
            .await
            .ok_or_else(|| {
                GpuInitError::AdapterUnavailable(
                    "no compatible graphics adapter was found".to_owned(),
                )
            })?;

        let adapter_info = GpuAdapterInfo::from(adapter.get_info());
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("GhostEngine GPU device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults(),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .map_err(|error| GpuInitError::DeviceRequestFailed(error.to_string()))?;

        Ok(Self {
            _instance: instance,
            _adapter: adapter,
            _device: device,
            _queue: queue,
            adapter_info,
        })
    }

    /// Returns stable, backend-independent information about the selected adapter.
    #[must_use]
    pub fn adapter_info(&self) -> &GpuAdapterInfo {
        &self.adapter_info
    }
}

/// A rectangle expressed in target pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl GpuRect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn is_valid(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .into_iter()
            .all(f32::is_finite)
            && self.width > 0.0
            && self.height > 0.0
            && (self.x + self.width).is_finite()
            && (self.y + self.height).is_finite()
    }
}

/// A non-premultiplied RGBA color with normalized channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuColor {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

impl From<crate::Color> for GpuColor {
    fn from(color: crate::Color) -> Self {
        Self::from_rgba8(color.r, color.g, color.b, color.a)
    }
}

impl GpuColor {
    #[must_use]
    pub const fn rgba(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    #[must_use]
    pub fn from_rgba8(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red: f32::from(red) / 255.0,
            green: f32::from(green) / 255.0,
            blue: f32::from(blue) / 255.0,
            alpha: f32::from(alpha) / 255.0,
        }
    }

    fn is_valid(self) -> bool {
        [self.red, self.green, self.blue, self.alpha]
            .into_iter()
            .all(|channel| channel.is_finite() && (0.0..=1.0).contains(&channel))
    }
}

/// A triangle expressed in target pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuTriangle {
    pub points: [crate::Vector; 3],
    pub color: GpuColor,
}

impl GpuTriangle {
    #[must_use]
    pub const fn new(points: [crate::Vector; 3], color: GpuColor) -> Self {
        Self { points, color }
    }

    fn is_valid(self) -> bool {
        self.points
            .iter()
            .all(|point| point.x.is_finite() && point.y.is_finite())
            && self.color.is_valid()
    }
}

/// Fill rule used when tessellating a flattened path for GPU rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuPathFillRule {
    EvenOdd,
    NonZero,
}

/// One solid rectangle submitted to the GPU in a batch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuRectInstance {
    pub rect: GpuRect,
    pub color: GpuColor,
}

impl GpuRectInstance {
    #[must_use]
    pub const fn new(rect: GpuRect, color: GpuColor) -> Self {
        Self { rect, color }
    }
}

/// One ordered run in a translated display-list batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GpuDisplayListBatch {
    Rectangles { start: usize, count: usize },
    Triangles { start: usize, count: usize },
}

/// Errors returned while creating or using a GPU render target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuRenderError {
    InvalidDimensions {
        width: u32,
        height: u32,
    },
    DimensionsExceedDeviceLimit {
        width: u32,
        height: u32,
        limit: u32,
    },
    InvalidRectangle,
    InvalidTriangle,
    InvalidColor,
    AllocationFailed {
        requested_bytes: usize,
    },
    UnsupportedDisplayListCommand,
    BatchTooLarge {
        requested_bytes: u64,
        limit_bytes: u64,
    },
}

impl fmt::Display for GpuRenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions { width, height } => {
                write!(
                    formatter,
                    "GPU target dimensions must be non-zero (got {width}x{height})"
                )
            }
            Self::DimensionsExceedDeviceLimit {
                width,
                height,
                limit,
            } => write!(
                formatter,
                "GPU target dimensions {width}x{height} exceed the device limit of {limit}"
            ),
            Self::InvalidRectangle => write!(
                formatter,
                "GPU rectangle must have finite coordinates and positive dimensions"
            ),
            Self::InvalidTriangle => formatter.write_str("GPU triangle coordinates must be finite"),
            Self::InvalidColor => write!(
                formatter,
                "GPU color channels must be finite values between 0 and 1"
            ),
            Self::AllocationFailed { requested_bytes } => write!(
                formatter,
                "could not allocate {requested_bytes} bytes for the GPU rectangle batch"
            ),
            Self::UnsupportedDisplayListCommand => formatter.write_str(
                "the display list contains commands not yet supported by the GPU backend"
            ),
            Self::BatchTooLarge {
                requested_bytes,
                limit_bytes,
            } => write!(
                formatter,
                "GPU rectangle batch needs {requested_bytes} bytes, exceeding the {limit_bytes}-byte buffer limit"
            ),
        }
    }
}

impl std::error::Error for GpuRenderError {}

fn validate_target_dimensions(width: u32, height: u32, limit: u32) -> Result<(), GpuRenderError> {
    if width == 0 || height == 0 {
        return Err(GpuRenderError::InvalidDimensions { width, height });
    }
    if width > limit || height > limit {
        return Err(GpuRenderError::DimensionsExceedDeviceLimit {
            width,
            height,
            limit,
        });
    }
    Ok(())
}

/// Encodes the viewport uniform without allocating a temporary heap buffer.
fn viewport_uniform_bytes(width: u32, height: u32) -> [u8; 16] {
    let values = [width as f32, height as f32, 0.0_f32, 0.0_f32];
    let mut bytes = [0_u8; 16];
    for (index, value) in values.into_iter().enumerate() {
        let offset = index * 4;
        bytes[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
    }
    bytes
}

/// An off-screen RGBA8 render target with a first hardware-accelerated 2D
/// primitive pipeline. The target stays on the GPU; no CPU readback is done.
pub struct GpuOffscreenTarget<'a> {
    context: &'a GpuContext,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    triangle_pipeline: wgpu::RenderPipeline,
    triangle_vertex_buffer: wgpu::Buffer,
    triangle_vertex_capacity: u64,
    triangle_vertex_staging: Vec<u8>,
    // Retain translated display-list geometry across frames.
    display_list_triangles: Vec<GpuTriangle>,
    // Reuse the compact rectangle batch and path-coverage scratch across frames.
    display_list_rectangles: Vec<GpuRectInstance>,
    // Ordered ranges let rectangles and tessellated paths share one render pass.
    display_list_batches: Vec<GpuDisplayListBatch>,
    display_list_antialias_scratch: crate::display_list::GpuAntialiasScratch,
    // Reuse direct-path tessellation and triangle staging across calls.
    path_triangles: Vec<GpuTriangle>,
    path_tessellation_scratch: crate::gpu_tessellation::TessellationScratch,
    antialias_scratch: crate::display_list::GpuAntialiasScratch,
    tessellation_scratch: crate::gpu_tessellation::TessellationScratch,
    _uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    vertex_buffer: wgpu::Buffer,
    vertex_capacity: u64,
    // Retain CPU-side upload storage between frames to avoid repeated allocations.
    vertex_staging: Vec<u8>,
    width: u32,
    height: u32,
}

impl<'a> GpuOffscreenTarget<'a> {
    /// Creates an off-screen target and its solid-rectangle pipeline.
    pub fn new(context: &'a GpuContext, width: u32, height: u32) -> Result<Self, GpuRenderError> {
        validate_target_dimensions(
            width,
            height,
            context._device.limits().max_texture_dimension_2d,
        )?;

        let texture = context._device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GhostEngine 2D off-screen target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let shader = context
            ._device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("GhostEngine solid rectangle WGSL"),
                source: wgpu::ShaderSource::Wgsl(
                    r#"
struct Params {
    viewport: vec2<f32>,
    _padding: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> params: Params;

struct VertexInput {
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    input: VertexInput
) -> VertexOutput {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0)
    );
    let pixel_position = input.rect.xy + corners[vertex_index] * input.rect.zw;
    let clip = vec2<f32>(
        (pixel_position.x / params.viewport.x) * 2.0 - 1.0,
        1.0 - (pixel_position.y / params.viewport.y) * 2.0
    );

    var output: VertexOutput;
    output.position = vec4<f32>(clip, 0.0, 1.0);
    output.color = input.color;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
"#
                    .into(),
                ),
            });

        let bind_group_layout =
            context
                ._device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("GhostEngine rectangle parameters layout"),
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

        let uniform_buffer = context._device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GhostEngine rectangle viewport"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let viewport_bytes = viewport_uniform_bytes(width, height);
        context
            ._queue
            .write_buffer(&uniform_buffer, 0, &viewport_bytes);

        const INSTANCE_STRIDE: u64 = 32;
        let vertex_capacity = INSTANCE_STRIDE;
        let vertex_buffer = context._device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GhostEngine rectangle instances"),
            size: vertex_capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = context
            ._device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("GhostEngine rectangle parameters bind group"),
                layout: &bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                }],
            });

        let pipeline_layout =
            context
                ._device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("GhostEngine solid rectangle pipeline layout"),
                    bind_group_layouts: &[&bind_group_layout],
                    push_constant_ranges: &[],
                });
        let vertex_attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let pipeline = context
            ._device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("GhostEngine solid rectangle pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: INSTANCE_STRIDE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &vertex_attributes,
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        let triangle_shader = context
            ._device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("GhostEngine solid triangle WGSL"),
                source: wgpu::ShaderSource::Wgsl(
                    r#"
struct Params {
    viewport: vec2<f32>,
    _padding: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> params: Params;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let clip = vec2<f32>(
        (input.position.x / params.viewport.x) * 2.0 - 1.0,
        1.0 - (input.position.y / params.viewport.y) * 2.0
    );
    var output: VertexOutput;
    output.position = vec4<f32>(clip, 0.0, 1.0);
    output.color = input.color;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
"#
                    .into(),
                ),
            });
        let triangle_attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let triangle_pipeline =
            context
                ._device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("GhostEngine solid triangle pipeline"),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &triangle_shader,
                        entry_point: Some("vs_main"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[wgpu::VertexBufferLayout {
                            array_stride: 24,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &triangle_attributes,
                        }],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &triangle_shader,
                        entry_point: Some("fs_main"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face: wgpu::FrontFace::Ccw,
                        cull_mode: None,
                        unclipped_depth: false,
                        polygon_mode: wgpu::PolygonMode::Fill,
                        conservative: false,
                    },
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    multiview: None,
                    cache: None,
                });
        const TRIANGLE_VERTEX_STRIDE: u64 = 24;
        let triangle_vertex_capacity = TRIANGLE_VERTEX_STRIDE * 3;
        let triangle_vertex_buffer = context._device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GhostEngine triangle vertices"),
            size: triangle_vertex_capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            context,
            _texture: texture,
            view,
            pipeline,
            triangle_pipeline,
            triangle_vertex_buffer,
            triangle_vertex_capacity,
            triangle_vertex_staging: Vec::new(),
            display_list_triangles: Vec::new(),
            display_list_rectangles: Vec::new(),
            display_list_batches: Vec::new(),
            display_list_antialias_scratch: crate::display_list::GpuAntialiasScratch::default(),
            path_triangles: Vec::new(),
            path_tessellation_scratch: crate::gpu_tessellation::TessellationScratch::default(),
            antialias_scratch: crate::display_list::GpuAntialiasScratch::default(),
            tessellation_scratch: crate::gpu_tessellation::TessellationScratch::default(),
            _uniform_buffer: uniform_buffer,
            bind_group,
            vertex_buffer,
            vertex_capacity,
            vertex_staging: Vec::new(),
            width,
            height,
        })
    }

    /// Renders supported display-list primitives in their original order.
    ///
    /// Rectangle-compatible runs stay instanced; complex paths use triangle
    /// geometry. Both buffers are uploaded before one render pass, where the
    /// pipeline switches only at run boundaries.
    pub fn render_display_list(
        &mut self,
        display_list: &crate::DisplayList,
    ) -> Result<(), GpuRenderError> {
        let mut rectangles = core::mem::take(&mut self.display_list_rectangles);
        let mut triangles = core::mem::take(&mut self.display_list_triangles);
        let mut batches = core::mem::take(&mut self.display_list_batches);
        let translation = display_list.gpu_mixed_batches_into(
            self.width,
            self.height,
            &mut rectangles,
            &mut triangles,
            &mut batches,
            &mut self.tessellation_scratch,
            &mut self.display_list_antialias_scratch,
        );
        let result = translation.and_then(|clear_color| {
            self.render_mixed_batches(&rectangles, &triangles, &batches, clear_color)
        });
        self.display_list_rectangles = rectangles;
        self.display_list_triangles = triangles;
        self.display_list_batches = batches;
        result
    }

    fn render_mixed_batches(
        &mut self,
        rectangles: &[GpuRectInstance],
        triangles: &[GpuTriangle],
        batches: &[GpuDisplayListBatch],
        clear_color: GpuColor,
    ) -> Result<(), GpuRenderError> {
        if !clear_color.is_valid() {
            return Err(GpuRenderError::InvalidColor);
        }
        for instance in rectangles {
            if !instance.rect.is_valid() {
                return Err(GpuRenderError::InvalidRectangle);
            }
            if !instance.color.is_valid() {
                return Err(GpuRenderError::InvalidColor);
            }
        }
        for triangle in triangles {
            if !triangle.is_valid() {
                return Err(GpuRenderError::InvalidTriangle);
            }
        }

        const RECT_STRIDE: u64 = 32;
        const TRIANGLE_VERTEX_STRIDE: u64 = 24;
        let max_buffer_size = self.context._device.limits().max_buffer_size;
        let rectangle_bytes = u64::try_from(rectangles.len())
            .ok()
            .and_then(|count| count.checked_mul(RECT_STRIDE))
            .ok_or(GpuRenderError::BatchTooLarge {
                requested_bytes: u64::MAX,
                limit_bytes: max_buffer_size,
            })?;
        let triangle_vertices = u64::try_from(triangles.len())
            .ok()
            .and_then(|count| count.checked_mul(3))
            .ok_or(GpuRenderError::BatchTooLarge {
                requested_bytes: u64::MAX,
                limit_bytes: max_buffer_size,
            })?;
        let triangle_bytes = triangle_vertices
            .checked_mul(TRIANGLE_VERTEX_STRIDE)
            .ok_or(GpuRenderError::BatchTooLarge {
                requested_bytes: u64::MAX,
                limit_bytes: max_buffer_size,
            })?;
        if rectangle_bytes > max_buffer_size || triangle_bytes > max_buffer_size {
            return Err(GpuRenderError::BatchTooLarge {
                requested_bytes: rectangle_bytes.max(triangle_bytes),
                limit_bytes: max_buffer_size,
            });
        }
        let rectangle_count = u32::try_from(rectangles.len()).map_err(|_| {
            GpuRenderError::BatchTooLarge {
                requested_bytes: rectangle_bytes,
                limit_bytes: max_buffer_size,
            }
        })?;
        let triangle_vertex_count = u32::try_from(triangle_vertices).map_err(|_| {
            GpuRenderError::BatchTooLarge {
                requested_bytes: triangle_bytes,
                limit_bytes: max_buffer_size,
            }
        })?;

        if rectangle_count > 0 {
            let capacity = usize::try_from(rectangle_bytes).map_err(|_| {
                GpuRenderError::BatchTooLarge {
                    requested_bytes: rectangle_bytes,
                    limit_bytes: max_buffer_size.min(usize::MAX as u64),
                }
            })?;
            self.vertex_staging.clear();
            self.vertex_staging.try_reserve(capacity).map_err(|_| {
                GpuRenderError::AllocationFailed { requested_bytes: capacity }
            })?;
            for instance in rectangles {
                for value in [
                    instance.rect.x,
                    instance.rect.y,
                    instance.rect.width,
                    instance.rect.height,
                    instance.color.red,
                    instance.color.green,
                    instance.color.blue,
                    instance.color.alpha,
                ] {
                    self.vertex_staging.extend_from_slice(&value.to_ne_bytes());
                }
            }
            if rectangle_bytes > self.vertex_capacity {
                let new_capacity = rectangle_bytes
                    .checked_next_power_of_two()
                    .unwrap_or(rectangle_bytes)
                    .min(max_buffer_size);
                self.vertex_buffer = self.context._device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("GhostEngine expanded mixed rectangle buffer"),
                    size: new_capacity,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.vertex_capacity = new_capacity;
            }
            self.context._queue.write_buffer(
                &self.vertex_buffer,
                0,
                &self.vertex_staging,
            );
        }

        if triangle_vertex_count > 0 {
            let capacity = usize::try_from(triangle_bytes).map_err(|_| {
                GpuRenderError::BatchTooLarge {
                    requested_bytes: triangle_bytes,
                    limit_bytes: max_buffer_size.min(usize::MAX as u64),
                }
            })?;
            self.triangle_vertex_staging.clear();
            self.triangle_vertex_staging.try_reserve(capacity).map_err(|_| {
                GpuRenderError::AllocationFailed { requested_bytes: capacity }
            })?;
            for triangle in triangles {
                for point in triangle.points {
                    for value in [
                        point.x,
                        point.y,
                        triangle.color.red,
                        triangle.color.green,
                        triangle.color.blue,
                        triangle.color.alpha,
                    ] {
                        self.triangle_vertex_staging.extend_from_slice(&value.to_ne_bytes());
                    }
                }
            }
            if triangle_bytes > self.triangle_vertex_capacity {
                let new_capacity = triangle_bytes
                    .checked_next_power_of_two()
                    .unwrap_or(triangle_bytes)
                    .min(max_buffer_size);
                self.triangle_vertex_buffer =
                    self.context._device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("GhostEngine expanded mixed triangle buffer"),
                        size: new_capacity,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                self.triangle_vertex_capacity = new_capacity;
            }
            self.context._queue.write_buffer(
                &self.triangle_vertex_buffer,
                0,
                &self.triangle_vertex_staging,
            );
        }

        let mut encoder = self.context._device.create_command_encoder(
            &wgpu::CommandEncoderDescriptor {
                label: Some("GhostEngine mixed 2D display-list encoder"),
            },
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GhostEngine ordered mixed 2D display-list pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear_color.red),
                            g: f64::from(clear_color.green),
                            b: f64::from(clear_color.blue),
                            a: f64::from(clear_color.alpha),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            for batch in batches {
                match *batch {
                    GpuDisplayListBatch::Rectangles { start, count } => {
                        let start = u32::try_from(start).map_err(|_| {
                            GpuRenderError::BatchTooLarge {
                                requested_bytes: rectangle_bytes,
                                limit_bytes: max_buffer_size,
                            }
                        })?;
                        let end = u32::try_from(start as usize + count).map_err(|_| {
                            GpuRenderError::BatchTooLarge {
                                requested_bytes: rectangle_bytes,
                                limit_bytes: max_buffer_size,
                            }
                        })?;
                        pass.set_pipeline(&self.pipeline);
                        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                        pass.draw(0..6, start..end);
                    }
                    GpuDisplayListBatch::Triangles { start, count } => {
                        let first = start.checked_mul(3).ok_or(
                            GpuRenderError::BatchTooLarge {
                                requested_bytes: triangle_bytes,
                                limit_bytes: max_buffer_size,
                            },
                        )?;
                        let end = start.checked_add(count).and_then(|value| value.checked_mul(3))
                            .ok_or(GpuRenderError::BatchTooLarge {
                                requested_bytes: triangle_bytes,
                                limit_bytes: max_buffer_size,
                            })?;
                        let first = u32::try_from(first).map_err(|_| {
                            GpuRenderError::BatchTooLarge {
                                requested_bytes: triangle_bytes,
                                limit_bytes: max_buffer_size,
                            }
                        })?;
                        let end = u32::try_from(end).map_err(|_| {
                            GpuRenderError::BatchTooLarge {
                                requested_bytes: triangle_bytes,
                                limit_bytes: max_buffer_size,
                            }
                        })?;
                        pass.set_pipeline(&self.triangle_pipeline);
                        pass.set_vertex_buffer(0, self.triangle_vertex_buffer.slice(..));
                        pass.draw(first..end, 0..1);
                    }
                }
            }
        }
        self.context._queue.submit(Some(encoder.finish()));
        Ok(())
    }

    /// Clears the target and draws tessellated path triangles on the GPU.
    ///
    /// The path must already be flattened and transformed into target pixel
    /// coordinates. This entry point is useful for incremental GPU path
    /// integration; DisplayList routing is handled separately.
    pub fn render_path(
        &mut self,
        geometry: &crate::FlattenedPath,
        fill_rule: GpuPathFillRule,
        color: GpuColor,
        clear_color: GpuColor,
    ) -> Result<(), GpuRenderError> {
        if !color.is_valid() || !clear_color.is_valid() {
            return Err(GpuRenderError::InvalidColor);
        }
        let rule = match fill_rule {
            GpuPathFillRule::EvenOdd => crate::gpu_tessellation::FillRule::EvenOdd,
            GpuPathFillRule::NonZero => crate::gpu_tessellation::FillRule::NonZero,
        };
        let mut triangles = core::mem::take(&mut self.path_triangles);
        triangles.clear();
        let tessellation_result = {
            let mesh = self.path_tessellation_scratch.tessellate(geometry, rule);
            triangles
                .try_reserve_exact(mesh.len())
                .map_err(|_| GpuRenderError::AllocationFailed {
                    requested_bytes: mesh
                        .len()
                        .saturating_mul(core::mem::size_of::<GpuTriangle>()),
                })
                .map(|()| {
                    triangles.extend(
                        mesh.iter()
                            .copied()
                            .map(|points| GpuTriangle::new(points, color)),
                    );
                })
        };
        let result =
            tessellation_result.and_then(|()| self.render_triangles(&triangles, clear_color));
        self.path_triangles = triangles;
        result
    }

    /// Clears the target and draws a batch of solid triangles in one GPU pass.
    ///
    /// Vertices contain target-pixel positions and per-vertex RGBA colors.
    /// Triangle order is preserved for alpha blending.
    pub fn render_triangles(
        &mut self,
        triangles: &[GpuTriangle],
        clear_color: GpuColor,
    ) -> Result<(), GpuRenderError> {
        if !clear_color.is_valid() {
            return Err(GpuRenderError::InvalidColor);
        }
        for triangle in triangles {
            if !triangle.is_valid() {
                return Err(GpuRenderError::InvalidTriangle);
            }
        }

        const VERTEX_STRIDE: u64 = 24;
        let triangle_count =
            u64::try_from(triangles.len()).map_err(|_| GpuRenderError::BatchTooLarge {
                requested_bytes: u64::MAX,
                limit_bytes: self.context._device.limits().max_buffer_size,
            })?;
        let vertex_count = triangle_count
            .checked_mul(3)
            .ok_or(GpuRenderError::BatchTooLarge {
                requested_bytes: u64::MAX,
                limit_bytes: self.context._device.limits().max_buffer_size,
            })?;
        let required_bytes =
            vertex_count
                .checked_mul(VERTEX_STRIDE)
                .ok_or(GpuRenderError::BatchTooLarge {
                    requested_bytes: u64::MAX,
                    limit_bytes: self.context._device.limits().max_buffer_size,
                })?;
        let max_buffer_size = self.context._device.limits().max_buffer_size;
        if required_bytes > max_buffer_size {
            return Err(GpuRenderError::BatchTooLarge {
                requested_bytes: required_bytes,
                limit_bytes: max_buffer_size,
            });
        }
        let vertex_count =
            u32::try_from(vertex_count).map_err(|_| GpuRenderError::BatchTooLarge {
                requested_bytes: required_bytes,
                limit_bytes: max_buffer_size,
            })?;

        if !triangles.is_empty() {
            let capacity =
                usize::try_from(required_bytes).map_err(|_| GpuRenderError::BatchTooLarge {
                    requested_bytes: required_bytes,
                    limit_bytes: max_buffer_size.min(usize::MAX as u64),
                })?;
            self.triangle_vertex_staging.clear();
            self.triangle_vertex_staging
                .try_reserve_exact(capacity)
                .map_err(|_| GpuRenderError::AllocationFailed {
                    requested_bytes: capacity,
                })?;
            for triangle in triangles {
                for point in triangle.points {
                    for value in [
                        point.x,
                        point.y,
                        triangle.color.red,
                        triangle.color.green,
                        triangle.color.blue,
                        triangle.color.alpha,
                    ] {
                        self.triangle_vertex_staging
                            .extend_from_slice(&value.to_ne_bytes());
                    }
                }
            }
            if required_bytes > self.triangle_vertex_capacity {
                let new_capacity = required_bytes
                    .checked_next_power_of_two()
                    .unwrap_or(required_bytes)
                    .min(max_buffer_size);
                self.triangle_vertex_buffer =
                    self.context._device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("GhostEngine expanded triangle vertex buffer"),
                        size: new_capacity,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                self.triangle_vertex_capacity = new_capacity;
            }
            self.context._queue.write_buffer(
                &self.triangle_vertex_buffer,
                0,
                &self.triangle_vertex_staging,
            );
        }

        let mut encoder =
            self.context
                ._device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("GhostEngine 2D triangle command encoder"),
                });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GhostEngine 2D triangle pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear_color.red),
                            g: f64::from(clear_color.green),
                            b: f64::from(clear_color.blue),
                            a: f64::from(clear_color.alpha),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.triangle_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            if vertex_count > 0 {
                pass.set_vertex_buffer(0, self.triangle_vertex_buffer.slice(..));
                pass.draw(0..vertex_count, 0..1);
            }
        }
        self.context._queue.submit(Some(encoder.finish()));
        Ok(())
    }

    /// Resizes the off-screen target without rebuilding its render pipeline.
    ///
    /// The new texture and view replace the previous target, while the device,
    /// queue, pipeline, bind group, and reusable instance buffer remain intact.
    /// The operation validates dimensions before changing the current target.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), GpuRenderError> {
        validate_target_dimensions(
            width,
            height,
            self.context._device.limits().max_texture_dimension_2d,
        )?;

        if (width, height) == (self.width, self.height) {
            return Ok(());
        }

        let texture = self
            .context
            ._device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("GhostEngine 2D resized off-screen target"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let viewport_bytes = viewport_uniform_bytes(width, height);
        self.context
            ._queue
            .write_buffer(&self._uniform_buffer, 0, &viewport_bytes);

        self._texture = texture;
        self.view = view;
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Returns the target dimensions in pixels.
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Clears the target and draws one solid rectangle on the GPU.
    pub fn render_rect(
        &mut self,
        rect: GpuRect,
        color: GpuColor,
        clear_color: GpuColor,
    ) -> Result<(), GpuRenderError> {
        self.render_rects(&[GpuRectInstance::new(rect, color)], clear_color)
    }

    /// Clears the target and draws a batch of solid rectangles in one GPU pass.
    ///
    /// Rectangles are submitted as one vertex buffer and one draw call, avoiding
    /// a separate render pass and pipeline submission for every primitive.
    /// Coordinates use a top-left origin and target pixels; out-of-bounds
    /// geometry is clipped by the GPU viewport.
    pub fn render_rects(
        &mut self,
        rectangles: &[GpuRectInstance],
        clear_color: GpuColor,
    ) -> Result<(), GpuRenderError> {
        if !clear_color.is_valid() {
            return Err(GpuRenderError::InvalidColor);
        }

        for instance in rectangles {
            if !instance.rect.is_valid() {
                return Err(GpuRenderError::InvalidRectangle);
            }
            if !instance.color.is_valid() {
                return Err(GpuRenderError::InvalidColor);
            }
        }

        const INSTANCE_STRIDE: u64 = 32;
        let instance_count =
            u64::try_from(rectangles.len()).map_err(|_| GpuRenderError::BatchTooLarge {
                requested_bytes: u64::MAX,
                limit_bytes: self.context._device.limits().max_buffer_size,
            })?;
        let required_bytes =
            instance_count
                .checked_mul(INSTANCE_STRIDE)
                .ok_or(GpuRenderError::BatchTooLarge {
                    requested_bytes: u64::MAX,
                    limit_bytes: self.context._device.limits().max_buffer_size,
                })?;
        let max_buffer_size = self.context._device.limits().max_buffer_size;
        if required_bytes > max_buffer_size {
            return Err(GpuRenderError::BatchTooLarge {
                requested_bytes: required_bytes,
                limit_bytes: max_buffer_size,
            });
        }
        let instance_count =
            u32::try_from(instance_count).map_err(|_| GpuRenderError::BatchTooLarge {
                requested_bytes: required_bytes,
                limit_bytes: max_buffer_size,
            })?;

        if !rectangles.is_empty() {
            let vertex_capacity =
                usize::try_from(required_bytes).map_err(|_| GpuRenderError::BatchTooLarge {
                    requested_bytes: required_bytes,
                    limit_bytes: max_buffer_size.min(usize::MAX as u64),
                })?;
            self.vertex_staging.clear();
            self.vertex_staging
                .try_reserve_exact(vertex_capacity)
                .map_err(|_| GpuRenderError::AllocationFailed {
                    requested_bytes: vertex_capacity,
                })?;
            for instance in rectangles {
                let rect = instance.rect;
                let color = instance.color;
                for value in [
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    color.red,
                    color.green,
                    color.blue,
                    color.alpha,
                ] {
                    self.vertex_staging.extend_from_slice(&value.to_ne_bytes());
                }
            }

            if required_bytes > self.vertex_capacity {
                let new_capacity = required_bytes
                    .checked_next_power_of_two()
                    .unwrap_or(required_bytes)
                    .min(max_buffer_size);
                self.vertex_buffer = self.context._device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("GhostEngine expanded rectangle vertex buffer"),
                    size: new_capacity,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.vertex_capacity = new_capacity;
            }
            self.context
                ._queue
                .write_buffer(&self.vertex_buffer, 0, &self.vertex_staging);
        }

        let mut encoder =
            self.context
                ._device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("GhostEngine 2D rectangle command encoder"),
                });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GhostEngine 2D rectangle pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear_color.red),
                            g: f64::from(clear_color.green),
                            b: f64::from(clear_color.blue),
                            a: f64::from(clear_color.alpha),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            if instance_count > 0 {
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.draw(0..6, 0..instance_count);
            }
        }
        self.context._queue.submit(Some(encoder.finish()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{viewport_uniform_bytes, GpuColor, GpuRect};

    #[test]
    fn viewport_uniform_uses_expected_native_float_layout() {
        let bytes = viewport_uniform_bytes(1280, 720);
        let values: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|chunk| f32::from_ne_bytes(chunk.try_into().expect("four-byte float")))
            .collect();

        assert_eq!(values, [1280.0, 720.0, 0.0, 0.0]);
    }

    #[test]
    fn target_dimensions_reject_zero_extent() {
        assert_eq!(
            super::validate_target_dimensions(0, 480, 4096),
            Err(super::GpuRenderError::InvalidDimensions {
                width: 0,
                height: 480,
            })
        );
        assert_eq!(
            super::validate_target_dimensions(640, 0, 4096),
            Err(super::GpuRenderError::InvalidDimensions {
                width: 640,
                height: 0,
            })
        );
    }

    #[test]
    fn target_dimensions_reject_extent_above_device_limit() {
        assert_eq!(
            super::validate_target_dimensions(4097, 480, 4096),
            Err(super::GpuRenderError::DimensionsExceedDeviceLimit {
                width: 4097,
                height: 480,
                limit: 4096,
            })
        );
        assert_eq!(
            super::validate_target_dimensions(640, 4097, 4096),
            Err(super::GpuRenderError::DimensionsExceedDeviceLimit {
                width: 640,
                height: 4097,
                limit: 4096,
            })
        );
    }

    #[test]
    fn target_dimensions_accept_device_limit_boundary() {
        assert_eq!(super::validate_target_dimensions(4096, 4096, 4096), Ok(()));
    }

    #[test]
    fn rgba8_channels_are_normalized() {
        let color = GpuColor::from_rgba8(255, 128, 0, 64);

        assert_eq!(color.red, 1.0);
        assert!((color.green - 128.0 / 255.0).abs() < f32::EPSILON);
        assert_eq!(color.blue, 0.0);
        assert!((color.alpha - 64.0 / 255.0).abs() < f32::EPSILON);
    }

    #[test]
    fn cpu_color_converts_without_changing_straight_alpha_channels() {
        let source = crate::Color::rgba(12, 128, 240, 96);
        let converted = GpuColor::from(source);
        assert_eq!(converted, GpuColor::from_rgba8(12, 128, 240, 96));
    }

    #[test]
    fn color_rejects_non_finite_and_out_of_range_channels() {
        assert!(!GpuColor::rgba(f32::NAN, 0.0, 0.0, 1.0).is_valid());
        assert!(!GpuColor::rgba(0.0, 1.01, 0.0, 1.0).is_valid());
        assert!(!GpuColor::rgba(0.0, 0.0, 0.0, -0.01).is_valid());
        assert!(GpuColor::rgba(0.0, 0.5, 1.0, 1.0).is_valid());
    }

    #[test]
    fn rectangle_rejects_non_finite_and_non_positive_geometry() {
        assert!(!GpuRect::new(f32::NAN, 0.0, 1.0, 1.0).is_valid());
        assert!(!GpuRect::new(0.0, 0.0, 0.0, 1.0).is_valid());
        assert!(!GpuRect::new(0.0, 0.0, 1.0, f32::INFINITY).is_valid());
    }

    #[test]
    fn rectangle_rejects_overflowing_far_edges() {
        assert!(!GpuRect::new(f32::MAX, 0.0, f32::MAX, 1.0).is_valid());
        assert!(!GpuRect::new(0.0, f32::MAX, 1.0, f32::MAX).is_valid());
    }
}
