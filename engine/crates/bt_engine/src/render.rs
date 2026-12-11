//! A small forward renderer on wgpu. Instanced boxes, balls, capsules, cylinders and cones, lit by one sun with soft
//! shadows and up to 8 point lights, with procedural surface patterns, glass, a gradient sky and distance fog. The 3D
//! frame can render at a lower resolution than the screen (render scale); a full-screen pass scales it up, grades it
//! and adds the game's screen effects; the UI layer goes on top at full resolution.
//!
//! It draws into a window or web canvas (`new_for_surface`) or off-screen (`new_headless`, for screenshots and tests).

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::physics::{Mat4, Quat, Vec3};
use crate::ui::{ATLAS_SIZE, Ui, UiVertex};

const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const MAX_LIGHTS: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sky_top: [f32; 4],
    sky_horizon: [f32; 4],
    ground: [f32; 4],
    camera_pos: [f32; 4],
    fog: [f32; 4],
    info: [f32; 4],
    light_pos: [[f32; 4]; MAX_LIGHTS],
    light_color: [[f32; 4]; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostUniform {
    a: [f32; 4],
    tint: [f32; 4],
    flash: [f32; 4],
    fx: [f32; 4],
    out: [f32; 4],
}

/// What to draw. Boxes, balls, cylinders and cones are unit meshes scaled by `scale` (a box's full size, a ball's
/// diameter, a cylinder's diameter and height); a capsule's mesh is built for its exact size and `scale` stays at one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Box,
    Ball,
    Capsule {
        half_height: f32,
        radius: f32,
    },
    /// Along Y, radius 0.5, height 1.
    Cylinder,
    /// Along Y, base radius 0.5 at y = -0.5, tip at y = 0.5.
    Cone,
    /// A triangular prism: the triangle (-0.5, -0.5), (0.5, -0.5), (0, 0.5) in X-Y, from z = -0.5 to 0.5. Roofs.
    Wedge,
}

/// A procedural surface pattern, computed in world space (so it lines up across neighbouring boxes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Pattern {
    #[default]
    Plain = 0,
    Brick = 1,
    Siding = 2,
    Asphalt = 3,
    Grass = 4,
    Shingles = 5,
    Planks = 6,
    Tile = 7,
    Metal = 8,
    Leaves = 9,
}

#[derive(Clone, Copy, Debug)]
pub struct DrawItem {
    pub shape: Shape,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    /// Linear-space RGBA. Alpha below 1 draws it see-through (glass, water, flames).
    pub color: [f32; 4],
    /// 0 is lit normally, 1 ignores the lighting (stashes, flames, signs).
    pub glow: f32,
    pub pattern: Pattern,
}

impl DrawItem {
    pub fn new(shape: Shape, position: Vec3, rotation: Quat, scale: Vec3, color: [f32; 4]) -> Self {
        Self { shape, position, rotation, scale, color, glow: 0.0, pattern: Pattern::Plain }
    }
    /// An axis-aligned box from its centre and full size.
    pub fn cuboid(center: Vec3, size: Vec3, color: [f32; 4]) -> Self {
        Self::new(Shape::Box, center, Quat::IDENTITY, size, color)
    }
    pub fn glow(mut self, g: f32) -> Self {
        self.glow = g;
        self
    }
    pub fn pattern(mut self, p: Pattern) -> Self {
        self.pattern = p;
        self
    }
    fn instance(&self) -> Instance {
        let model = Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position);
        Instance { model: model.to_cols_array_2d(), color: self.color, extra: [self.glow, self.pattern as u32 as f32, 0.0, 0.0] }
    }
    fn clear(&self) -> bool {
        self.color[3] < 0.999
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    /// Vertical field of view, radians.
    pub fov_y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct PointLight {
    pub position: Vec3,
    /// Distance at which the light reaches zero, metres.
    pub radius: f32,
    /// Linear RGB times intensity.
    pub color: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct Lighting {
    /// Unit vector toward the sun.
    pub sun_dir: Vec3,
    pub sun_color: [f32; 3],
    pub sky_top: [f32; 3],
    pub sky_horizon: [f32; 3],
    pub ground: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    /// Half the width of the square the shadow map covers, centred on the camera target.
    pub shadow_extent: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            sun_dir: Vec3::new(-0.45, 0.8, -0.35).normalize(),
            sun_color: [1.08, 0.97, 0.84],
            sky_top: [0.30, 0.50, 0.85],
            sky_horizon: [0.72, 0.82, 0.93],
            ground: [0.34, 0.31, 0.26],
            fog_start: 50.0,
            fog_end: 190.0,
            shadow_extent: 34.0,
        }
    }
}

/// Screen effects and grading for one frame. The defaults are the game's normal look.
#[derive(Clone, Copy, Debug)]
pub struct PostFx {
    pub saturation: f32,
    /// Strength of the S-curve, 0..1.
    pub contrast: f32,
    pub vignette: f32,
    pub tint: [f32; 3],
    pub tint_amount: f32,
    pub flash: [f32; 3],
    pub flash_amount: f32,
    /// Hue rotation, radians.
    pub hue_shift: f32,
    pub wobble: f32,
    pub glitch: f32,
    /// 0 colour .. 1 grey.
    pub grey: f32,
}

impl Default for PostFx {
    fn default() -> Self {
        Self {
            saturation: 1.1,
            contrast: 0.22,
            vignette: 0.28,
            tint: [1.0, 1.0, 1.0],
            tint_amount: 0.0,
            flash: [1.0, 1.0, 1.0],
            flash_amount: 0.0,
            hue_shift: 0.0,
            wobble: 0.0,
            glitch: 0.0,
            grey: 0.0,
        }
    }
}

/// Graphics quality. The game's presets and its automatic resolution governor change these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Shadow map size in texels; 0 turns sun shadows off.
    pub shadow_size: u32,
    /// Anti-aliasing samples: 1 or 4.
    pub msaa: u32,
    /// The 3D frame's size relative to the screen, 0.4..1.
    pub render_scale: f32,
    /// How many point lights to use, 0..8.
    pub lights: u32,
}

impl Default for Quality {
    fn default() -> Self {
        Self { shadow_size: 2048, msaa: 4, render_scale: 1.0, lights: 8 }
    }
}

/// Everything one frame needs.
pub struct Frame<'a> {
    pub camera: Camera,
    pub items: &'a [DrawItem],
    pub lights: &'a [PointLight],
    pub post: PostFx,
    pub ui: Option<&'a Ui>,
    /// Seconds, for animated effects (clouds, wobble, glitch).
    pub time: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum MeshKey {
    Box,
    Ball,
    Cylinder,
    Cone,
    Wedge,
    Capsule(u32, u32),
}

struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

/// Instances grouped by mesh, in one buffer.
#[derive(Default)]
struct Batch {
    groups: Vec<(MeshKey, u64, u32)>,
    clear_groups: Vec<(MeshKey, u64, u32)>,
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
}

struct Targets {
    _scene: wgpu::Texture,
    scene_view: wgpu::TextureView,
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    width: u32,
    height: u32,
}

struct Pipelines {
    main: wgpu::RenderPipeline,
    clear: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
}

struct Headless {
    output: wgpu::Texture,
    readback: wgpu::Buffer,
    padded_row: u32,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>,
    headless: Option<Headless>,
    output_format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
    quality: Quality,
    max_msaa: u32,
    targets: Targets,
    shadow: wgpu::TextureView,
    shadow_size: u32,
    globals: wgpu::Buffer,
    post_buffer: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    post_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    shadow_bind_group: wgpu::BindGroup,
    post_bind_group: wgpu::BindGroup,
    ui_bind_group: wgpu::BindGroup,
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: Pipelines,
    shadow_pipeline: wgpu::RenderPipeline,
    post_pipeline: wgpu::RenderPipeline,
    ui_pipeline: wgpu::RenderPipeline,
    shadow_sampler: wgpu::Sampler,
    linear_sampler: wgpu::Sampler,
    atlas: wgpu::Texture,
    atlas_version: u64,
    ui_buffer: wgpu::Buffer,
    ui_capacity: u64,
    meshes: HashMap<MeshKey, Mesh>,
    statics: Batch,
    dynamic: Batch,
    pub lighting: Lighting,
    /// Milliseconds the last frame took to encode and submit on the CPU.
    pub last_cpu_ms: f32,
}

fn texture(device: &wgpu::Device, label: &str, w: u32, h: u32, format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

impl Renderer {
    /// A renderer with no window. Picks any adapter, including a software one (Mesa's lavapipe) on machines without
    /// a graphics card.
    pub fn new_headless(width: u32, height: u32) -> Result<Self, String> {
        pollster::block_on(async {
            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
            desc.backends = wgpu::Backends::VULKAN | wgpu::Backends::GL | wgpu::Backends::METAL | wgpu::Backends::DX12;
            let instance = wgpu::Instance::new(desc);
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })
                .await
                .map_err(|e| format!("no graphics adapter: {e}"))?;
            Self::build(adapter, None, width, height).await
        })
    }

    /// A renderer that presents to a window or canvas surface made from `instance`.
    pub async fn new_for_surface(instance: &wgpu::Instance, surface: wgpu::Surface<'static>, width: u32, height: u32) -> Result<Self, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("no graphics adapter: {e}"))?;
        Self::build(adapter, Some(surface), width, height).await
    }

    async fn build(adapter: wgpu::Adapter, surface: Option<wgpu::Surface<'static>>, width: u32, height: u32) -> Result<Self, String> {
        let (width, height) = (width.max(1), height.max(1));
        let adapter_info = adapter.get_info();
        let base_limits =
            if adapter_info.backend == wgpu::Backend::Gl { wgpu::Limits::downlevel_webgl2_defaults() } else { wgpu::Limits::downlevel_defaults() };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("bt device"),
                required_limits: base_limits.using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("device: {e}"))?;
        let samples_ok = |f: wgpu::TextureFormat| adapter.get_texture_format_features(f).flags.sample_count_supported(4);
        let max_msaa = if samples_ok(SCENE_FORMAT) && samples_ok(DEPTH_FORMAT) { 4 } else { 1 };

        let (surface, output_format, headless) = match surface {
            Some(s) => {
                let caps = s.get_capabilities(&adapter);
                let format =
                    caps.formats.iter().copied().find(|f| f.is_srgb()).or_else(|| caps.formats.first().copied()).ok_or("the surface supports no formats")?;
                let mut config = s.get_default_config(&adapter, width, height).ok_or("the surface can't be used with this adapter")?;
                config.format = format;
                config.present_mode = wgpu::PresentMode::AutoVsync;
                config.alpha_mode = caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto);
                s.configure(&device, &config);
                (Some((s, config)), format, None)
            }
            None => {
                let f = wgpu::TextureFormat::Rgba8UnormSrgb;
                (None, f, Some(Self::make_headless(&device, width, height)))
            }
        };

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bt shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let post_shader = device
            .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("bt post"), source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()) });
        let ui_shader = device
            .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("bt ui"), source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()) });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let post_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post"),
            size: std::mem::size_of::<PostUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let uniform_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals layout"),
            entries: &[
                uniform_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        // The shadow pass draws into the shadow map, so it can't also sample it: it gets a layout without bindings 1 and 2.
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("shadow layout"), entries: &[uniform_entry(0)] });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post layout"),
            entries: &[
                uniform_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow globals"),
            layout: &shadow_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("main"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let shadow_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow"),
            bind_group_layouts: &[Some(&shadow_layout)],
            immediate_size: 0,
        });
        let post_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[Some(&post_layout)],
            immediate_size: 0,
        });

        let quality = Quality { msaa: max_msaa.min(4), ..Default::default() };
        let pipelines = Self::make_pipelines(&device, &shader, &pipeline_layout, quality.msaa);
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&shadow_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &Self::vertex_layouts(),
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(Self::depth_state(true, wgpu::CompareFunction::Less, wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 })),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let full_target = |blend: Option<wgpu::BlendState>| [Some(wgpu::ColorTargetState { format: output_format, blend, write_mask: wgpu::ColorWrites::ALL })];
        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post"),
            layout: Some(&post_pipeline_layout),
            vertex: wgpu::VertexState { module: &post_shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_post"),
                compilation_options: Default::default(),
                targets: &full_target(None),
            }),
            multiview_mask: None,
            cache: None,
        });
        let ui_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui"),
            layout: Some(&post_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &ui_shader,
                entry_point: Some("vs_ui"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &ui_shader,
                entry_point: Some("fs_ui"),
                compilation_options: Default::default(),
                targets: &full_target(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            }),
            multiview_mask: None,
            cache: None,
        });

        let targets = Self::make_targets(&device, width, height, quality);
        let (shadow, shadow_size) = Self::make_shadow(&device, &queue, quality.shadow_size);
        let bind_group = Self::make_main_bind_group(&device, &layout, &globals, &shadow, &shadow_sampler);
        let post_bind_group = Self::make_post_bind_group(&device, &post_layout, &post_buffer, &targets.scene_view, &linear_sampler);
        let atlas = texture(
            &device,
            "ui atlas",
            ATLAS_SIZE,
            ATLAS_SIZE,
            wgpu::TextureFormat::R8Unorm,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let ui_bind_group = Self::make_post_bind_group(&device, &post_layout, &post_buffer, &atlas.create_view(&Default::default()), &linear_sampler);
        let ui_capacity = 16384;
        let ui_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui vertices"),
            size: ui_capacity * std::mem::size_of::<UiVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut r = Self {
            device,
            queue,
            adapter_info,
            surface,
            headless,
            output_format,
            width,
            height,
            quality,
            max_msaa,
            targets,
            shadow,
            shadow_size,
            globals,
            post_buffer,
            layout,
            post_layout,
            bind_group,
            shadow_bind_group,
            post_bind_group,
            ui_bind_group,
            shader,
            pipeline_layout,
            pipelines,
            shadow_pipeline,
            post_pipeline,
            ui_pipeline,
            shadow_sampler,
            linear_sampler,
            atlas,
            atlas_version: 0,
            ui_buffer,
            ui_capacity,
            meshes: HashMap::new(),
            statics: Batch::default(),
            dynamic: Batch::default(),
            lighting: Lighting::default(),
            last_cpu_ms: 0.0,
        };
        r.add_mesh(MeshKey::Box, cube());
        r.add_mesh(MeshKey::Ball, sphere(0.5, 24, 16));
        r.add_mesh(MeshKey::Cylinder, cylinder(0.5, 0.5, 24));
        r.add_mesh(MeshKey::Cone, cylinder(0.5, 0.0, 24));
        r.add_mesh(MeshKey::Wedge, wedge());
        Ok(r)
    }

    fn make_headless(device: &wgpu::Device, width: u32, height: u32) -> Headless {
        let output = texture(
            device,
            "output",
            width,
            height,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let padded_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Headless { output, readback, padded_row }
    }

    fn vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
        const VERTEX: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        const INSTANCE: [wgpu::VertexAttribute; 6] =
            wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4];
        [
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &VERTEX }),
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &INSTANCE,
            }),
        ]
    }

    fn depth_state(write: bool, compare: wgpu::CompareFunction, bias: wgpu::DepthBiasState) -> wgpu::DepthStencilState {
        wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled: Some(write), depth_compare: Some(compare), stencil: Default::default(), bias }
    }

    fn make_pipelines(device: &wgpu::Device, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, samples: u32) -> Pipelines {
        let target = |blend: Option<wgpu::BlendState>| [Some(wgpu::ColorTargetState { format: SCENE_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })];
        let make = |label: &str,
                    vs: &str,
                    fs: &str,
                    buffers: &[Option<wgpu::VertexBufferLayout>],
                    cull: Option<wgpu::Face>,
                    depth: wgpu::DepthStencilState,
                    blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: shader, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { cull_mode: cull, ..Default::default() },
                depth_stencil: Some(depth),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState { module: shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &target(blend) }),
                multiview_mask: None,
                cache: None,
            })
        };
        let vl = Self::vertex_layouts();
        Pipelines {
            main: make(
                "main",
                "vs_main",
                "fs_main",
                &vl,
                Some(wgpu::Face::Back),
                Self::depth_state(true, wgpu::CompareFunction::Less, Default::default()),
                None,
            ),
            clear: make(
                "clear",
                "vs_main",
                "fs_clear",
                &vl,
                None,
                Self::depth_state(false, wgpu::CompareFunction::Less, Default::default()),
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ),
            sky: make("sky", "vs_sky", "fs_sky", &[], None, Self::depth_state(false, wgpu::CompareFunction::Always, Default::default()), None),
        }
    }

    fn make_targets(device: &wgpu::Device, width: u32, height: u32, q: Quality) -> Targets {
        let s = q.render_scale.clamp(0.25, 1.0);
        let (w, h) = (((width as f32 * s).round() as u32).max(1), ((height as f32 * s).round() as u32).max(1));
        let scene = texture(device, "scene", w, h, SCENE_FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let scene_view = scene.create_view(&Default::default());
        let msaa =
            (q.msaa > 1).then(|| texture(device, "msaa", w, h, SCENE_FORMAT, q.msaa, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default()));
        let depth = texture(device, "depth", w, h, DEPTH_FORMAT, q.msaa.max(1), wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        Targets { _scene: scene, scene_view, msaa, depth, width: w, height: h }
    }

    /// The shadow map. With shadows off it's a 1x1 map cleared to "far", so everything reads as lit.
    fn make_shadow(device: &wgpu::Device, queue: &wgpu::Queue, size: u32) -> (wgpu::TextureView, u32) {
        let s = if size == 0 { 1 } else { size.clamp(256, 4096) };
        let view = texture(device, "shadow", s, s, DEPTH_FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)
            .create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("clear shadow") });
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        queue.submit(Some(encoder.finish()));
        (view, if size == 0 { 0 } else { s })
    }

    fn make_main_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        shadow: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(shadow) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }

    fn make_post_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        buffer: &wgpu::Buffer,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }

    /// The graphics adapter in use, such as "llvmpipe (Vulkan)".
    pub fn adapter(&self) -> String {
        format!("{} ({:?})", self.adapter_info.name, self.adapter_info.backend)
    }

    /// The most anti-aliasing samples this device supports here (1 or 4).
    pub fn max_msaa(&self) -> u32 {
        self.max_msaa
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// The 3D frame's size in pixels after the render scale.
    pub fn scene_size(&self) -> (u32, u32) {
        (self.targets.width, self.targets.height)
    }

    /// Changes the quality; rebuilds only what the change needs.
    pub fn set_quality(&mut self, mut q: Quality) {
        q.msaa = if q.msaa > 1 && self.max_msaa > 1 { 4 } else { 1 };
        q.render_scale = q.render_scale.clamp(0.25, 1.0);
        q.lights = q.lights.min(MAX_LIGHTS as u32);
        if q == self.quality {
            return;
        }
        let old = self.quality;
        self.quality = q;
        if q.msaa != old.msaa {
            self.pipelines = Self::make_pipelines(&self.device, &self.shader, &self.pipeline_layout, q.msaa);
        }
        if q.msaa != old.msaa || (q.render_scale - old.render_scale).abs() > 1e-4 {
            self.rebuild_targets();
        }
        if q.shadow_size != old.shadow_size {
            let (view, size) = Self::make_shadow(&self.device, &self.queue, q.shadow_size);
            self.shadow = view;
            self.shadow_size = size;
            self.bind_group = Self::make_main_bind_group(&self.device, &self.layout, &self.globals, &self.shadow, &self.shadow_sampler);
        }
    }

    fn rebuild_targets(&mut self) {
        self.targets = Self::make_targets(&self.device, self.width, self.height, self.quality);
        self.post_bind_group = Self::make_post_bind_group(&self.device, &self.post_layout, &self.post_buffer, &self.targets.scene_view, &self.linear_sampler);
    }

    /// The window or canvas changed size.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (width, height) = (width.max(1), height.max(1));
        if width == self.width && height == self.height {
            return;
        }
        self.width = width;
        self.height = height;
        if let Some((s, config)) = &mut self.surface {
            config.width = width;
            config.height = height;
            s.configure(&self.device, config);
        }
        if self.headless.is_some() {
            self.headless = Some(Self::make_headless(&self.device, width, height));
        }
        self.rebuild_targets();
    }

    fn add_mesh(&mut self, key: MeshKey, (vertices, indices): (Vec<Vertex>, Vec<u32>)) {
        let v = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let i = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.meshes.insert(key, Mesh { vertices: v, indices: i, count: indices.len() as u32 });
    }

    fn key_of(&mut self, shape: Shape) -> MeshKey {
        match shape {
            Shape::Box => MeshKey::Box,
            Shape::Ball => MeshKey::Ball,
            Shape::Cylinder => MeshKey::Cylinder,
            Shape::Cone => MeshKey::Cone,
            Shape::Wedge => MeshKey::Wedge,
            Shape::Capsule { half_height, radius } => {
                let key = MeshKey::Capsule((half_height * 1000.0).round() as u32, (radius * 1000.0).round() as u32);
                if !self.meshes.contains_key(&key) {
                    self.add_mesh(key, capsule(half_height, radius, 16, 6));
                }
                key
            }
        }
    }

    fn fill_batch(&mut self, items: &[DrawItem], into_static: bool) {
        let mut opaque: HashMap<MeshKey, Vec<Instance>> = HashMap::new();
        let mut clear: HashMap<MeshKey, Vec<Instance>> = HashMap::new();
        for it in items {
            let key = self.key_of(it.shape);
            if it.clear() { clear.entry(key).or_default() } else { opaque.entry(key).or_default() }.push(it.instance());
        }
        let mut all: Vec<Instance> = Vec::with_capacity(items.len());
        let order = |map: HashMap<MeshKey, Vec<Instance>>, all: &mut Vec<Instance>| {
            let mut keys: Vec<MeshKey> = map.keys().copied().collect();
            keys.sort();
            let mut out = Vec::new();
            for k in keys {
                let list = &map[&k];
                out.push((k, all.len() as u64, list.len() as u32));
                all.extend_from_slice(list);
            }
            out
        };
        let groups = order(opaque, &mut all);
        let clear_groups = order(clear, &mut all);
        let batch = if into_static { &mut self.statics } else { &mut self.dynamic };
        batch.groups = groups;
        batch.clear_groups = clear_groups;
        let need = all.len().max(1) as u64;
        if batch.buffer.is_none() || need > batch.capacity {
            batch.capacity = need.next_power_of_two().max(256);
            batch.buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(if into_static { "static instances" } else { "instances" }),
                size: batch.capacity * std::mem::size_of::<Instance>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if !all.is_empty() {
            self.queue.write_buffer(batch.buffer.as_ref().unwrap(), 0, bytemuck::cast_slice(&all));
        }
    }

    /// Sets the scenery that never moves (streets, buildings). It's uploaded once and drawn every frame with the
    /// frame's own items.
    pub fn set_static(&mut self, items: &[DrawItem]) {
        self.fill_batch(items, true);
    }

    fn write_uniforms(&mut self, frame: &Frame) {
        // camera and sun (glam's older matrix helpers, which match wgpu's 0..1 depth range)
        let camera = &frame.camera;
        #[allow(deprecated)]
        let (view, proj, light_view, light_proj) = {
            let aspect = self.width as f32 / self.height as f32;
            let l = &self.lighting;
            let e = l.shadow_extent;
            // snap the shadow camera to whole texels so shadows don't shimmer as the camera moves
            let texel = 2.0 * e / self.shadow_size.max(1) as f32;
            let snap = |v: f32| (v / texel).floor() * texel;
            let center = Vec3::new(snap(camera.target.x), snap(camera.target.y), snap(camera.target.z));
            (
                Mat4::look_at_rh(camera.eye, camera.target, Vec3::Y),
                Mat4::perspective_rh(camera.fov_y, aspect, 0.1, 500.0),
                Mat4::look_at_rh(center + l.sun_dir * 90.0, center, Vec3::Y),
                Mat4::orthographic_rh(-e, e, -e, e, 1.0, 220.0),
            )
        };
        let view_proj = proj * view;
        let l = &self.lighting;
        let mut light_pos = [[0.0; 4]; MAX_LIGHTS];
        let mut light_color = [[0.0; 4]; MAX_LIGHTS];
        let n = frame.lights.len().min(self.quality.lights as usize);
        for (k, pl) in frame.lights.iter().take(n).enumerate() {
            light_pos[k] = [pl.position.x, pl.position.y, pl.position.z, pl.radius.max(0.1)];
            light_color[k] = [pl.color[0], pl.color[1], pl.color[2], 0.0];
        }
        let g = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            light_view_proj: (light_proj * light_view).to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            sun_dir: [l.sun_dir.x, l.sun_dir.y, l.sun_dir.z, 0.0],
            sun_color: [l.sun_color[0], l.sun_color[1], l.sun_color[2], 1.0],
            sky_top: [l.sky_top[0], l.sky_top[1], l.sky_top[2], 1.0],
            sky_horizon: [l.sky_horizon[0], l.sky_horizon[1], l.sky_horizon[2], 1.0],
            ground: [l.ground[0], l.ground[1], l.ground[2], 1.0],
            camera_pos: [camera.eye.x, camera.eye.y, camera.eye.z, 1.0],
            fog: [l.fog_start, l.fog_end, 1.0 / self.shadow_size.max(1) as f32, frame.time],
            info: [n as f32, if self.shadow_size > 0 { 1.0 } else { 0.0 }, 0.0, 0.0],
            light_pos,
            light_color,
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        let p = &frame.post;
        let manual = if self.output_format.is_srgb() { 0.0 } else { 1.0 };
        let pu = PostUniform {
            a: [p.saturation, p.contrast, p.vignette, frame.time],
            tint: [p.tint[0], p.tint[1], p.tint[2], p.tint_amount],
            flash: [p.flash[0], p.flash[1], p.flash[2], p.flash_amount],
            fx: [p.hue_shift, p.wobble, p.glitch, p.grey],
            out: [manual, self.width as f32, self.height as f32, 0.0],
        };
        self.queue.write_buffer(&self.post_buffer, 0, bytemuck::bytes_of(&pu));
    }

    fn upload_ui(&mut self, ui: &Ui) -> u32 {
        let (pixels, version) = ui.atlas();
        if version != self.atlas_version {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.atlas, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ATLAS_SIZE), rows_per_image: Some(ATLAS_SIZE) },
                wgpu::Extent3d { width: ATLAS_SIZE, height: ATLAS_SIZE, depth_or_array_layers: 1 },
            );
            self.atlas_version = version;
        }
        let n = ui.verts.len() as u64;
        if n == 0 {
            return 0;
        }
        if n > self.ui_capacity {
            self.ui_capacity = n.next_power_of_two();
            self.ui_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ui vertices"),
                size: self.ui_capacity * std::mem::size_of::<UiVertex>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        self.queue.write_buffer(&self.ui_buffer, 0, bytemuck::cast_slice(&ui.verts));
        n as u32
    }

    fn draw_batch(&self, pass: &mut wgpu::RenderPass<'_>, batch: &Batch, clear: bool) {
        let Some(buffer) = &batch.buffer else { return };
        let stride = std::mem::size_of::<Instance>() as u64;
        for &(key, first, count) in if clear { &batch.clear_groups } else { &batch.groups } {
            let mesh = &self.meshes[&key];
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(first * stride..(first + count as u64) * stride));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.count, 0, 0..count);
        }
    }

    fn encode(&mut self, frame: &Frame, output: &wgpu::TextureView) -> wgpu::CommandEncoder {
        self.fill_batch(frame.items, false);
        self.write_uniforms(frame);
        let ui_count = frame.ui.map(|u| self.upload_ui(u)).unwrap_or(0);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        if self.shadow_size > 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &self.shadow_bind_group, &[]);
            self.draw_batch(&mut pass, &self.statics, false);
            self.draw_batch(&mut pass, &self.dynamic, false);
        }
        {
            let (view, resolve) = match &self.targets.msaa {
                Some(m) => (m, Some(&self.targets.scene_view)),
                None => (&self.targets.scene_view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: if resolve.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.pipelines.main);
            self.draw_batch(&mut pass, &self.statics, false);
            self.draw_batch(&mut pass, &self.dynamic, false);
            pass.set_pipeline(&self.pipelines.clear);
            self.draw_batch(&mut pass, &self.statics, true);
            self.draw_batch(&mut pass, &self.dynamic, true);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post and ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.post_pipeline);
            pass.set_bind_group(0, &self.post_bind_group, &[]);
            pass.draw(0..3, 0..1);
            if ui_count > 0 {
                pass.set_pipeline(&self.ui_pipeline);
                pass.set_bind_group(0, &self.ui_bind_group, &[]);
                pass.set_vertex_buffer(0, self.ui_buffer.slice(..ui_count as u64 * std::mem::size_of::<UiVertex>() as u64));
                pass.draw(0..ui_count, 0..1);
            }
        }
        encoder
    }

    /// Draws a frame to the window or canvas and presents it. Returns false when the frame was skipped (the window is
    /// hidden or the surface needed reconfiguring).
    pub fn present(&mut self, frame: &Frame) -> bool {
        let start = crate::clock::now();
        let Some((surface, config)) = &self.surface else { return false };
        let tex = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.configure(&self.device, config);
                return false;
            }
            _ => return false,
        };
        let view = tex.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.output_format), ..Default::default() });
        let encoder = self.encode(frame, &view);
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(tex);
        self.last_cpu_ms = ((crate::clock::now() - start) * 1000.0) as f32;
        true
    }

    /// Draws a frame off-screen and returns it as tightly packed sRGB RGBA8 rows (headless renderers only).
    pub fn capture(&mut self, frame: &Frame) -> Vec<u8> {
        let start = crate::clock::now();
        let output = self.headless.as_ref().expect("capture needs a headless renderer").output.create_view(&Default::default());
        let mut encoder = self.encode(frame, &output);
        let h = self.headless.as_ref().unwrap();
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &h.output, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &h.readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(h.padded_row), rows_per_image: Some(self.height) },
            },
            wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = h.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let row = self.width as usize * 4;
        let mut out = vec![0u8; row * self.height as usize];
        {
            let data = slice.get_mapped_range().expect("the readback buffer maps after the frame finishes");
            for y in 0..self.height as usize {
                let src = y * h.padded_row as usize;
                out[y * row..(y + 1) * row].copy_from_slice(&data[src..src + row]);
            }
        }
        h.readback.unmap();
        self.last_cpu_ms = ((crate::clock::now() - start) * 1000.0) as f32;
        out
    }
}

/// A unit cube centred on the origin, flat-shaded.
fn cube() -> (Vec<Vertex>, Vec<u32>) {
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let mut v = Vec::with_capacity(24);
    let mut i = Vec::with_capacity(36);
    for (n, a, b) in faces {
        let (n, a, b) = (Vec3::from(n), Vec3::from(a), Vec3::from(b));
        let base = v.len() as u32;
        for (sa, sb) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = n * 0.5 + a * 0.5 * sa + b * 0.5 * sb;
            v.push(Vertex { pos: p.into(), normal: n.into() });
        }
        // counter-clockwise when seen from outside: a × b must point along n
        if a.cross(b).dot(n) > 0.0 {
            i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            i.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    (v, i)
}

/// Flat-shaded convex faces, each listed counter-clockwise seen from outside.
fn faces_mesh(faces: &[Vec<[f32; 3]>]) -> (Vec<Vertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for f in faces {
        let (a, b, c) = (Vec3::from(f[0]), Vec3::from(f[1]), Vec3::from(f[2]));
        let n = (b - a).cross(c - a).normalize();
        let base = v.len() as u32;
        for p in f {
            v.push(Vertex { pos: *p, normal: n.into() });
        }
        for k in 1..f.len() as u32 - 1 {
            idx.extend_from_slice(&[base, base + k, base + k + 1]);
        }
    }
    (v, idx)
}

/// The roof prism (see [`Shape::Wedge`]).
fn wedge() -> (Vec<Vertex>, Vec<u32>) {
    let (a0, b0, c0) = ([-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.0, 0.5, -0.5]);
    let (a1, b1, c1) = ([-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.0, 0.5, 0.5]);
    faces_mesh(&[
        vec![a1, b1, c1],     // front cap (+z)
        vec![b0, a0, c0],     // back cap (-z)
        vec![a0, b0, b1, a1], // bottom
        vec![b0, c0, c1, b1], // right slope
        vec![a1, c1, c0, a0], // left slope
    ])
}

/// A UV sphere.
fn sphere(radius: f32, segments: u32, rings: u32) -> (Vec<Vertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for r in 0..=rings {
        let phi = std::f32::consts::PI * r as f32 / rings as f32;
        for s in 0..=segments {
            let theta = std::f32::consts::TAU * s as f32 / segments as f32;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            v.push(Vertex { pos: (n * radius).into(), normal: n.into() });
        }
    }
    let w = segments + 1;
    for r in 0..rings {
        for s in 0..segments {
            let (a, b, c, d) = (r * w + s, (r + 1) * w + s, (r + 1) * w + s + 1, r * w + s + 1);
            idx.extend_from_slice(&[a, d, b, b, d, c]);
        }
    }
    (v, idx)
}

/// A capped cylinder (or cone when `top` is 0) along Y, height 1, centred on the origin.
fn cylinder(bottom: f32, top: f32, segments: u32) -> (Vec<Vertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    // side: smooth normals that lean with the slope
    let slope = bottom - top;
    for s in 0..=segments {
        let theta = std::f32::consts::TAU * s as f32 / segments as f32;
        let (c, sn) = (theta.cos(), theta.sin());
        let n = Vec3::new(c, slope, sn).normalize();
        v.push(Vertex { pos: [c * bottom, -0.5, sn * bottom], normal: n.into() });
        v.push(Vertex { pos: [c * top, 0.5, sn * top], normal: n.into() });
    }
    for s in 0..segments {
        let (a, b, c, d) = (2 * s, 2 * s + 1, 2 * s + 3, 2 * s + 2);
        idx.extend_from_slice(&[a, b, c, a, c, d]);
    }
    // caps
    for (y, r, ny) in [(-0.5_f32, bottom, -1.0_f32), (0.5, top, 1.0)] {
        if r <= 0.0 {
            continue;
        }
        let center = v.len() as u32;
        v.push(Vertex { pos: [0.0, y, 0.0], normal: [0.0, ny, 0.0] });
        for s in 0..=segments {
            let theta = std::f32::consts::TAU * s as f32 / segments as f32;
            v.push(Vertex { pos: [theta.cos() * r, y, theta.sin() * r], normal: [0.0, ny, 0.0] });
        }
        for s in 0..segments {
            let (a, b) = (center + 1 + s, center + 2 + s);
            if ny > 0.0 { idx.extend_from_slice(&[center, b, a]) } else { idx.extend_from_slice(&[center, a, b]) }
        }
    }
    (v, idx)
}

/// A capsule along Y: two half-spheres joined by a cylinder.
fn capsule(half_height: f32, radius: f32, segments: u32, cap_rings: u32) -> (Vec<Vertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let rings = cap_rings * 2 + 1;
    for r in 0..=rings {
        // top cap rings 0..=cap_rings, bottom cap rings cap_rings+1..=rings
        let (phi, y_off) = if r <= cap_rings {
            (std::f32::consts::FRAC_PI_2 * r as f32 / cap_rings as f32, half_height)
        } else {
            (std::f32::consts::FRAC_PI_2 * (1.0 + (r - cap_rings - 1) as f32 / cap_rings as f32), -half_height)
        };
        for s in 0..=segments {
            let theta = std::f32::consts::TAU * s as f32 / segments as f32;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            v.push(Vertex { pos: (n * radius + Vec3::new(0.0, y_off, 0.0)).into(), normal: n.into() });
        }
    }
    let w = segments + 1;
    for r in 0..rings {
        for s in 0..segments {
            let (a, b, c, d) = (r * w + s, (r + 1) * w + s, (r + 1) * w + s + 1, r * w + s + 1);
            idx.extend_from_slice(&[a, d, b, b, d, c]);
        }
    }
    (v, idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle winds counter-clockwise seen from outside (front faces), or back-face culling would hide it.
    fn faces_point_outward(name: &str, (v, i): (Vec<Vertex>, Vec<u32>)) {
        let mut bad = 0;
        let mut total = 0;
        for tri in i.chunks(3) {
            let (a, b, c) = (Vec3::from(v[tri[0] as usize].pos), Vec3::from(v[tri[1] as usize].pos), Vec3::from(v[tri[2] as usize].pos));
            let area = (b - a).cross(c - a);
            if area.length() < 1e-6 {
                continue; // degenerate triangles at the poles
            }
            let n = Vec3::from(v[tri[0] as usize].normal) + Vec3::from(v[tri[1] as usize].normal) + Vec3::from(v[tri[2] as usize].normal);
            total += 1;
            if area.dot(n) <= 0.0 {
                bad += 1;
            }
        }
        assert_eq!(bad, 0, "{name}: {bad} of {total} triangles wind inward");
    }

    #[test]
    fn meshes_face_outward() {
        faces_point_outward("cube", cube());
        faces_point_outward("sphere", sphere(0.5, 24, 16));
        faces_point_outward("capsule", capsule(0.2, 0.1, 20, 8));
        faces_point_outward("cylinder", cylinder(0.5, 0.5, 24));
        faces_point_outward("cone", cylinder(0.5, 0.0, 24));
        faces_point_outward("wedge", wedge());
    }
}
