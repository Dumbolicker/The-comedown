//! A forward renderer on wgpu. Instanced boxes, balls, capsules, cylinders, cones, wedges and the game's own meshes
//! (see `mesh`: trees, cars, street furniture; leaf cards are cut out of their textures), shaded physically
//! (GGX specular, Lambert diffuse) with photo-sourced surface textures (see `materials`), lit by one sun with soft
//! shadows, up to 8 point lights and the sky, in high dynamic range. Around that: ground reflections (the world drawn
//! mirrored in the ground plane), light shafts through a thin haze (volumetric light), grass, flowers and litter grown
//! on the GPU around the camera, glowing surfaces with bloom, and a colour grade through a lookup table built from a
//! filmic "look" (see `grade`). The 3D frame can render at a lower resolution than the screen (render scale); a
//! full-screen pass scales it up and adds the game's screen effects; the UI layer goes on top at full resolution.
//!
//! On devices without float render targets it falls back to an 8-bit scene without bloom, light shafts or
//! reflections.
//!
//! It draws into a window or web canvas (`new_for_surface`) or off-screen (`new_headless`, for screenshots and tests).

mod ground;

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::grade::{self, Look};
use crate::materials::{self, MATERIALS, MaterialSet};
use crate::mesh::{MeshData, MeshVertex};
use crate::physics::{Mat4, Quat, Vec3};
use crate::ui::{ATLAS_SIZE, Ui, UiVertex};
use ground::GroundMask;

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const LDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const MAX_LIGHTS: usize = 8;
/// How many things that flatten the grass (people, cars) the renderer takes per frame, nearest first.
pub const MAX_PUSHERS: usize = 8;
const LAYERS: usize = MATERIALS.len();
/// Grass cell size in metres (up to five blades each) and the litter grid's cells per side (the shader agrees).
const GRASS_CELL: f32 = 0.3;
const BLADE_VERTICES: u32 = 75;
const LITTER_CELLS: u32 = 48;
/// The mirror plane for ground reflections: the street's surface.
const PLANE_Y: f32 = 0.0;
/// Bloom: at most this many halvings; light above the threshold (linear) spills, the knee softens the cut, and the
/// strength scales what is added back.
const BLOOM_LEVELS: usize = 6;
const BLOOM_THRESHOLD: f32 = 1.1;
const BLOOM_KNEE: f32 = 0.6;
const BLOOM_STRENGTH: f32 = 0.13;
/// How far the light shafts march, metres.
const SHAFT_RANGE: f32 = 90.0;
/// The scenery that never moves is kept in squares this wide, metres: each pass draws only the squares its view
/// takes in (a street-level view sees about a third of the town, the sun's shadow map a 68 m square of it).
const CHUNK: f32 = 48.0;
const DEFAULT_ROUGH: f32 = 0.65;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    extra: [f32; 4],
    mat: [f32; 4],
}

/// Matches `Globals` in common.wgsl.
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
    misc: [f32; 4],
    screen: [f32; 4],
    wind: [f32; 4],
    grass: [f32; 4],
    mask: [f32; 4],
    vol: [f32; 4],
    light_pos: [[f32; 4]; MAX_LIGHTS],
    light_color: [[f32; 4]; MAX_LIGHTS],
    pushers: [[f32; 4]; MAX_PUSHERS],
    layers: [[f32; 4]; LAYERS],
    layer_params: [[f32; 4]; LAYERS],
}

/// Matches `Post` in post.wgsl (and its first field, `Post` in ui.wgsl).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostUniform {
    out: [f32; 4],
    a: [f32; 4],
    tint: [f32; 4],
    flash: [f32; 4],
    fx: [f32; 4],
    comp: [f32; 4],
    lut: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BloomUniform {
    texel: [f32; 4],
    mode: [f32; 4],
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
    /// One of the meshes given to `Renderer::set_meshes`, by its place in that list (scale 1 is its own size).
    Mesh(u16),
}

/// How a surface's texture is laid on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TexMap {
    /// Projected along the world's axes, so neighbouring boxes line up (scenery).
    #[default]
    World = 0,
    /// Projected in the object's own frame, so the texture moves with it (pieces that tumble).
    Object = 1,
    /// The mesh's own texture coordinates, in metres (bark up a branch).
    Uv = 2,
    /// A leaf card: the mesh's coordinates across the card, cut out along the card's leaves.
    Cutout = 3,
}

/// A surface: a plain colour, or one of the photo-sourced material sets (see `materials`), mapped in world space so
/// a texture lines up across neighbouring boxes. The item's colour stays the surface's average colour.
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
    Concrete = 10,
    Plaster = 11,
    Bark = 12,
    Corrugated = 13,
    Dirt = 14,
    Pavers = 15,
    /// Painted wood: window frames, fascias, porch posts.
    Trim = 16,
    Fabric = 17,
    /// Leaf cards (with `DrawItem::cutout`).
    LeavesBroad = 18,
    LeavesMaple = 19,
    LeavesOak = 20,
    Needles = 21,
}

#[derive(Clone, Copy, Debug)]
pub struct DrawItem {
    pub shape: Shape,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    /// Linear-space RGBA. Alpha below 1 draws it see-through (glass, water, flames).
    pub color: [f32; 4],
    /// 0 is lit normally, 1 ignores the lighting (stashes, smoke).
    pub glow: f32,
    /// Light the surface gives off, as a multiple of its colour. Above about 1 it blooms (signs, lamps, flames).
    pub emit: f32,
    pub pattern: Pattern,
    /// How rough a plain surface is, 0 mirror .. 1 matte. Textured surfaces take theirs from the texture.
    pub rough: f32,
    /// 0 for paint, plastic, wood and stone; 1 for bare metal.
    pub metal: f32,
    pub tex: TexMap,
    /// Rounds a box's edges in the shading (radius, metres): the highlight along an edge that anything made has.
    pub bevel: f32,
    /// How much the wind moves the mesh's swaying parts (trees and bushes: about 1).
    pub sway: f32,
}

impl DrawItem {
    pub fn new(shape: Shape, position: Vec3, rotation: Quat, scale: Vec3, color: [f32; 4]) -> Self {
        Self {
            shape,
            position,
            rotation,
            scale,
            color,
            glow: 0.0,
            emit: 0.0,
            pattern: Pattern::Plain,
            rough: DEFAULT_ROUGH,
            metal: 0.0,
            tex: TexMap::World,
            bevel: 0.0,
            sway: 0.0,
        }
    }
    /// An axis-aligned box from its centre and full size.
    pub fn cuboid(center: Vec3, size: Vec3, color: [f32; 4]) -> Self {
        Self::new(Shape::Box, center, Quat::IDENTITY, size, color)
    }
    pub fn glow(mut self, g: f32) -> Self {
        self.glow = g;
        self
    }
    pub fn emit(mut self, e: f32) -> Self {
        self.emit = e;
        self
    }
    pub fn pattern(mut self, p: Pattern) -> Self {
        self.pattern = p;
        self
    }
    pub fn rough(mut self, r: f32) -> Self {
        self.rough = r;
        self
    }
    pub fn metal(mut self, m: f32) -> Self {
        self.metal = m;
        self
    }
    /// Map the texture in the object's own frame (pieces that move and tumble) rather than the world's.
    pub fn local(mut self) -> Self {
        self.tex = TexMap::Object;
        self
    }
    /// Map the texture by the mesh's own coordinates.
    pub fn uv(mut self) -> Self {
        self.tex = TexMap::Uv;
        self
    }
    /// A mesh of leaf cards, cut out along the leaves of its pattern.
    pub fn cutout(mut self) -> Self {
        self.tex = TexMap::Cutout;
        self
    }
    pub fn bevel(mut self, radius: f32) -> Self {
        self.bevel = radius;
        self
    }
    pub fn sway(mut self, k: f32) -> Self {
        self.sway = k;
        self
    }
    fn instance(&self) -> Instance {
        let model = Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position);
        let bevel = if matches!(self.shape, Shape::Box) { self.bevel.max(0.0) } else { 0.0 };
        Instance {
            model: model.to_cols_array_2d(),
            color: self.color,
            extra: [self.glow, self.pattern as u32 as f32, self.emit, bevel],
            mat: [self.rough, self.metal, self.tex as u32 as f32, self.sway],
        }
    }
    fn clear(&self) -> bool {
        self.color[3] < 0.999 && self.tex != TexMap::Cutout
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

/// The sun, sky and weather.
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
    /// Haze at the ground for the light shafts, per metre of view.
    pub haze: f32,
    /// Height over which the haze thins to a third, metres.
    pub haze_height: f32,
    /// Puddles on paving: 0 dry .. 1 soaked.
    pub wetness: f32,
    /// Wind for the grass: direction in x and z, and strength.
    pub wind: [f32; 2],
    pub wind_strength: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            // late afternoon, about 38 degrees up: long shadows and light low enough to stream through gaps
            sun_dir: Vec3::new(-0.55, 0.55, -0.45).normalize(),
            sun_color: [1.12, 0.96, 0.8],
            // a clear sky is a deep blue overhead and much dimmer than a sunlit wall; paler toward the horizon
            sky_top: [0.16, 0.30, 0.68],
            sky_horizon: [0.56, 0.66, 0.80],
            ground: [0.34, 0.31, 0.26],
            // the haze thickens from 60 m and hides everything by 480 m, just inside the far plane (500 m): the
            // town is 274 by 282 m, so its far side shows through the haze from any corner
            fog_start: 60.0,
            fog_end: 480.0,
            shadow_extent: 34.0,
            haze: 0.0022,
            haze_height: 24.0,
            wetness: 0.4,
            wind: [0.8, 0.6],
            wind_strength: 0.35,
        }
    }
}

/// Screen effects for one frame, on top of the look. The defaults change nothing but the vignette.
#[derive(Clone, Copy, Debug)]
pub struct PostFx {
    /// Times the look's saturation.
    pub saturation: f32,
    /// An extra S-curve, 0..1.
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
    /// Times the look's exposure.
    pub exposure: f32,
}

impl Default for PostFx {
    fn default() -> Self {
        Self {
            saturation: 1.0,
            contrast: 0.0,
            vignette: 0.28,
            tint: [1.0, 1.0, 1.0],
            tint_amount: 0.0,
            flash: [1.0, 1.0, 1.0],
            flash_amount: 0.0,
            hue_shift: 0.0,
            wobble: 0.0,
            glitch: 0.0,
            grey: 0.0,
            exposure: 1.0,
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
    /// Bright light spills softly around itself.
    pub bloom: bool,
    /// Steps of the light-shaft march (16 is plenty), 0 turns light shafts off.
    pub volumetric: u32,
    /// Ground reflections (puddles, polished floors), drawn at half resolution.
    pub reflections: bool,
    /// Grass cells per side of the grid around the camera (0.3 m each), 0 turns grass, flowers and litter off.
    pub grass: u32,
    /// Surface texture size in texels (128, 256 or 512), 0 for plain colours.
    pub textures: u32,
}

impl Default for Quality {
    fn default() -> Self {
        Self { shadow_size: 2048, msaa: 4, render_scale: 1.0, lights: 8, bloom: true, volumetric: 16, reflections: true, grass: 144, textures: 512 }
    }
}

/// Everything one frame needs.
pub struct Frame<'a> {
    pub camera: Camera,
    pub items: &'a [DrawItem],
    pub lights: &'a [PointLight],
    pub post: PostFx,
    pub ui: Option<&'a Ui>,
    /// Seconds, for animated effects (clouds, wind, wobble, glitch).
    pub time: f32,
    /// Things that push the grass aside: position and radius. The nearest few are used.
    pub pushers: &'a [(Vec3, f32)],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum MeshKey {
    Box,
    Ball,
    Cylinder,
    Cone,
    Wedge,
    Capsule(u32, u32),
    Custom(u16),
}

struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    /// The mesh's own bounds (its corners at its smallest and largest coordinates).
    lo: Vec3,
    hi: Vec3,
}

/// A run of instances of one mesh, and the world-space box they all fit in (everywhere, for the frame's own items).
#[derive(Clone, Copy)]
struct Run {
    key: MeshKey,
    first: u64,
    count: u32,
    lo: Vec3,
    hi: Vec3,
}

/// The six planes a view-projection matrix keeps things between (wgpu's clip space: depth 0..1), each facing in.
#[derive(Clone, Copy)]
struct Frustum([glam::Vec4; 6]);

impl Frustum {
    fn new(m: Mat4) -> Self {
        let r = |i| m.row(i);
        Self([r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1), r(2), r(3) - r(2)])
    }
    /// Whether any of the box can be in view: it's out only if it lies wholly behind one plane.
    fn sees(&self, lo: Vec3, hi: Vec3) -> bool {
        if !(lo.is_finite() && hi.is_finite()) {
            return true;
        }
        self.0.iter().all(|p| {
            let far_corner = Vec3::new(if p.x >= 0.0 { hi.x } else { lo.x }, if p.y >= 0.0 { hi.y } else { lo.y }, if p.z >= 0.0 { hi.z } else { lo.z });
            p.truncate().dot(far_corner) + p.w >= 0.0
        })
    }
}

/// Which view a pass draws: the camera, the sun's shadow map, or the camera mirrored in the ground.
#[derive(Clone, Copy)]
enum View {
    Camera,
    Sun,
    Mirror,
}

#[derive(Clone, Copy)]
enum Group {
    Opaque,
    Cut,
    Clear,
}

/// Instances grouped by mesh (and, for the scenery, by square), in one buffer.
#[derive(Default)]
struct Batch {
    groups: Vec<Run>,
    cut_groups: Vec<Run>,
    clear_groups: Vec<Run>,
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
}

struct MirrorTarget {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    width: u32,
    height: u32,
}

struct Targets {
    scene: wgpu::TextureView,
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    width: u32,
    height: u32,
    mirror: Option<MirrorTarget>,
    shafts: Option<wgpu::TextureView>,
    bloom: Vec<(wgpu::TextureView, u32, u32)>,
}

/// The pipelines that draw into the (possibly multisampled) scene.
struct Pipelines {
    main: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    clear: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    grass: wgpu::RenderPipeline,
    litter: wgpu::RenderPipeline,
}

/// The pipelines that don't depend on anti-aliasing.
struct Fixed {
    shadow: wgpu::RenderPipeline,
    shadow_cut: wgpu::RenderPipeline,
    mirror_main: wgpu::RenderPipeline,
    mirror_cut: wgpu::RenderPipeline,
    mirror_sky: wgpu::RenderPipeline,
    shafts: wgpu::RenderPipeline,
    bloom_down: wgpu::RenderPipeline,
    bloom_up: wgpu::RenderPipeline,
    post: wgpu::RenderPipeline,
    ui: wgpu::RenderPipeline,
}

struct Layouts {
    scene: wgpu::BindGroupLayout,
    shadow: wgpu::BindGroupLayout,
    shafts: wgpu::BindGroupLayout,
    bloom: wgpu::BindGroupLayout,
    post: wgpu::BindGroupLayout,
    scene_pipeline: wgpu::PipelineLayout,
}

struct Binds {
    scene: wgpu::BindGroup,
    mirror: wgpu::BindGroup,
    shadow: wgpu::BindGroup,
    shafts: wgpu::BindGroup,
    post: wgpu::BindGroup,
    ui: wgpu::BindGroup,
    /// Bloom passes in order: bind group (source), target level, and whether it adds onto the target.
    bloom: Vec<(wgpu::BindGroup, usize, bool)>,
}

struct Materials {
    albedo: wgpu::TextureView,
    nrh: wgpu::TextureView,
    means: Vec<[f32; 3]>,
    /// Texels per side, 0 for the plain stand-ins.
    size: u32,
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
    /// The scene renders to a float target (high dynamic range); without one, to 8 bits with fewer effects.
    hdr: bool,
    scene_format: wgpu::TextureFormat,
    anisotropic: bool,
    targets: Targets,
    shadow: wgpu::TextureView,
    shadow_size: u32,
    globals: wgpu::Buffer,
    mirror_globals: wgpu::Buffer,
    post_buffer: wgpu::Buffer,
    layouts: Layouts,
    binds: Binds,
    shader: wgpu::ShaderModule,
    pipelines: Pipelines,
    fixed: Fixed,
    shadow_sampler: wgpu::Sampler,
    linear_sampler: wgpu::Sampler,
    material_sampler: wgpu::Sampler,
    materials: Materials,
    /// A texture size to decode before the next frame (decoding waits until the game has set its quality).
    materials_pending: Option<u32>,
    mask: wgpu::TextureView,
    mask_params: [f32; 4],
    lut: wgpu::Texture,
    lut_view: wgpu::TextureView,
    look: Look,
    /// A 1x1 texture bound where a pass's real input is turned off.
    blank: wgpu::TextureView,
    atlas: wgpu::Texture,
    atlas_version: u64,
    ui_buffer: wgpu::Buffer,
    ui_capacity: u64,
    meshes: HashMap<MeshKey, Mesh>,
    statics: Batch,
    dynamic: Batch,
    /// What each view can see this frame (camera, sun, mirror), for culling the scenery.
    views: [Frustum; 3],
    pub lighting: Lighting,
    /// Milliseconds the last frame took to encode and submit on the CPU.
    pub last_cpu_ms: f32,
    /// Scenery instances the last frame drew in its camera, shadow and mirror passes, and how many there are.
    pub statics_drawn: [u32; 3],
    pub statics_total: u32,
    /// Instanced draws the last frame issued for the scene, and the triangles they drew (the scenery's, then the
    /// frame's own items'), all passes together.
    pub draw_calls: u32,
    pub triangles: [u64; 2],
    drawn: std::cell::Cell<[u32; 3]>,
    calls: std::cell::Cell<(u32, [u64; 2])>,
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

fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&Default::default())
}

const RT: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);

fn depth_state(write: bool, compare: wgpu::CompareFunction, bias: wgpu::DepthBiasState) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled: Some(write), depth_compare: Some(compare), stencil: Default::default(), bias }
}

fn vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    const VERTEX: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 9 => Float32x2, 10 => Float32x4];
    const INSTANCE: [wgpu::VertexAttribute; 7] =
        wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
    [
        Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<MeshVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &VERTEX }),
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE,
        }),
    ]
}

/// A pipeline that draws scene geometry (or the sky, or grass) into a target of `format` with `samples` samples.
#[allow(clippy::too_many_arguments)]
fn scene_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    samples: u32,
    (label, vs, fs): (&str, &str, &str),
    buffers: &[Option<wgpu::VertexBufferLayout>],
    cull: Option<wgpu::Face>,
    depth: wgpu::DepthStencilState,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
        primitive: wgpu::PrimitiveState { cull_mode: cull, ..Default::default() },
        depth_stencil: Some(depth),
        multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// A full-screen triangle pass (`vs_full` in its module).
fn screen_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    (label, fs): (&str, &str),
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn make_pipelines(device: &wgpu::Device, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat, samples: u32) -> Pipelines {
    let vl = vertex_layouts();
    // premultiplied colour; the alpha channel keeps the distance written by what's behind the glass
    let clear_blend = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
    };
    let opaque = || depth_state(true, wgpu::CompareFunction::Less, Default::default());
    let p = |names, buffers: &[Option<wgpu::VertexBufferLayout>], cull, depth, blend| {
        scene_pipeline(device, shader, layout, format, samples, names, buffers, cull, depth, blend)
    };
    Pipelines {
        main: p(("main", "vs_main", "fs_main"), &vl, Some(wgpu::Face::Back), opaque(), None),
        // leaf cards are seen from both sides
        cutout: p(("cutout", "vs_main", "fs_cutout"), &vl, None, opaque(), None),
        clear: p(("clear", "vs_main", "fs_clear"), &vl, None, depth_state(false, wgpu::CompareFunction::Less, Default::default()), Some(clear_blend)),
        sky: p(("sky", "vs_sky", "fs_sky"), &[], None, depth_state(false, wgpu::CompareFunction::Always, Default::default()), None),
        grass: p(("grass", "vs_grass", "fs_grass"), &[], None, opaque(), None),
        litter: p(("litter", "vs_litter", "fs_grass"), &[], None, opaque(), None),
    }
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
        // a float scene needs to be drawable, readable, filterable and blendable (WebGL2: EXT_color_buffer_float)
        let float = adapter.get_texture_format_features(HDR_FORMAT);
        let hdr = float.allowed_usages.contains(RT)
            && float.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE | wgpu::TextureFormatFeatureFlags::BLENDABLE)
            && std::env::var("BT_FORCE_LDR").is_err();
        let scene_format = if hdr { HDR_FORMAT } else { LDR_FORMAT };
        let samples_ok = |f: wgpu::TextureFormat| adapter.get_texture_format_features(f).flags.sample_count_supported(4);
        let max_msaa = if samples_ok(scene_format) && samples_ok(DEPTH_FORMAT) { 4 } else { 1 };
        let anisotropic = adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::ANISOTROPIC_FILTERING);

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

        let module = |label: &str, src: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) })
        };
        let common = include_str!("common.wgsl");
        let shader = module("bt scene", format!("{common}\n{}", include_str!("shader.wgsl")));
        let shafts_shader = module("bt shafts", format!("{common}\n{}", include_str!("volume.wgsl")));
        let bloom_shader = module("bt bloom", include_str!("bloom.wgsl").to_string());
        let post_shader = module("bt post", include_str!("post.wgsl").to_string());
        let ui_shader = module("bt ui", include_str!("ui.wgsl").to_string());

        let uniform_buffer = |label: &str, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals = uniform_buffer("globals", std::mem::size_of::<Globals>());
        let mirror_globals = uniform_buffer("mirror globals", std::mem::size_of::<Globals>());
        let post_buffer = uniform_buffer("post", std::mem::size_of::<PostUniform>());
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
            ..Default::default()
        });
        let material_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("materials"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: if anisotropic { 8 } else { 1 },
            ..Default::default()
        });

        let entry = |binding: u32, visibility: wgpu::ShaderStages, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let tex = |view_dimension: wgpu::TextureViewDimension, filterable: bool| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension,
            multisampled: false,
        };
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let (vf, fr) = (wgpu::ShaderStages::VERTEX_FRAGMENT, wgpu::ShaderStages::FRAGMENT);
        use wgpu::TextureViewDimension::{D2, D2Array, D3};
        let layout = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let scene_layout = layout(
            "scene layout",
            &[
                entry(0, vf, uniform),
                entry(1, fr, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: D2, multisampled: false }),
                entry(2, fr, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                entry(3, fr, tex(D2Array, true)),
                entry(4, fr, tex(D2Array, true)),
                entry(5, fr, filtering),
                entry(6, fr, tex(D2, true)),
                entry(7, vf, filtering),
                entry(8, vf, tex(D2, true)),
            ],
        );
        // the shadow pass draws into the shadow map, so it can't also sample it: it gets the uniforms, and the leaf
        // cards' opacity (in the normal + roughness array)
        let shadow_layout = layout("shadow layout", &[entry(0, vf, uniform), entry(4, fr, tex(D2Array, true)), entry(5, fr, filtering)]);
        let shafts_layout = layout("shafts layout", &[entry(0, fr, tex(D2, false))]);
        let bloom_layout = layout("bloom layout", &[entry(0, fr, uniform), entry(1, fr, tex(D2, true)), entry(2, fr, filtering)]);
        let post_layout = layout(
            "post layout",
            &[
                entry(0, fr, uniform),
                entry(1, fr, tex(D2, true)),
                entry(2, fr, filtering),
                entry(3, fr, tex(D2, true)),
                entry(4, fr, tex(D2, true)),
                entry(5, fr, tex(D3, true)),
            ],
        );
        let ui_layout = layout("ui layout", &[entry(0, vf, uniform), entry(1, fr, tex(D2, true)), entry(2, fr, filtering)]);
        let pipeline_layout = |label: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: groups, immediate_size: 0 })
        };
        let scene_pl = pipeline_layout("scene", &[Some(&scene_layout)]);
        let shadow_pl = pipeline_layout("shadow", &[Some(&shadow_layout)]);
        let shafts_pl = pipeline_layout("shafts", &[Some(&scene_layout), Some(&shafts_layout)]);
        let bloom_pl = pipeline_layout("bloom", &[Some(&bloom_layout)]);
        let post_pl = pipeline_layout("post", &[Some(&post_layout)]);
        let ui_pl = pipeline_layout("ui", &[Some(&ui_layout)]);

        let quality = Quality { msaa: max_msaa.min(4), ..Default::default() };
        let quality =
            Quality { bloom: quality.bloom && hdr, reflections: quality.reflections && hdr, volumetric: if hdr { quality.volumetric } else { 0 }, ..quality };
        let pipelines = make_pipelines(&device, &shader, &scene_pl, scene_format, quality.msaa);
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::OVER,
        };
        let fixed = Fixed {
            shadow: device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_shadow"),
                    compilation_options: Default::default(),
                    buffers: &vertex_layouts(),
                },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less, wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 })),
                multisample: Default::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            }),
            shadow_cut: device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow cut-outs"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_shadow_cut"),
                    compilation_options: Default::default(),
                    buffers: &vertex_layouts(),
                },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less, wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 })),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_shadow_cut"),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            }),
            // the mirror flips handedness, so it culls the other faces
            mirror_main: scene_pipeline(
                &device,
                &shader,
                &scene_pl,
                scene_format,
                1,
                ("mirror", "vs_main", "fs_mirror"),
                &vertex_layouts(),
                Some(wgpu::Face::Front),
                depth_state(true, wgpu::CompareFunction::Less, Default::default()),
                None,
            ),
            mirror_cut: scene_pipeline(
                &device,
                &shader,
                &scene_pl,
                scene_format,
                1,
                ("mirror cut-outs", "vs_main", "fs_mirror_cut"),
                &vertex_layouts(),
                None,
                depth_state(true, wgpu::CompareFunction::Less, Default::default()),
                None,
            ),
            mirror_sky: scene_pipeline(
                &device,
                &shader,
                &scene_pl,
                scene_format,
                1,
                ("mirror sky", "vs_sky", "fs_sky"),
                &[],
                None,
                depth_state(false, wgpu::CompareFunction::Always, Default::default()),
                None,
            ),
            shafts: screen_pipeline(&device, &shafts_shader, &shafts_pl, ("light shafts", "fs_volume"), HDR_FORMAT, None),
            bloom_down: screen_pipeline(&device, &bloom_shader, &bloom_pl, ("bloom down", "fs_down"), scene_format, None),
            bloom_up: screen_pipeline(&device, &bloom_shader, &bloom_pl, ("bloom up", "fs_up"), scene_format, Some(additive)),
            post: screen_pipeline(&device, &post_shader, &post_pl, ("post", "fs_post"), output_format, None),
            ui: device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("ui"),
                layout: Some(&ui_pl),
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format: output_format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            }),
        };

        let targets = Self::make_targets(&device, width, height, quality, scene_format);
        let (shadow, shadow_size) = Self::make_shadow(&device, &queue, quality.shadow_size);
        let blank = view(&texture(&device, "blank", 1, 1, wgpu::TextureFormat::Rgba8Unorm, 1, wgpu::TextureUsages::TEXTURE_BINDING));
        let materials = Self::upload_materials(&device, &queue, None);
        let (mask, mask_params) = Self::upload_mask(&device, &queue, &GroundMask::empty());
        let look = Look::default();
        let lut = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("grade"),
            size: wgpu::Extent3d { width: grade::LUT_SIZE, height: grade::LUT_SIZE, depth_or_array_layers: grade::LUT_SIZE },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Self::write_lut(&queue, &lut, &look);
        let lut_view = lut.create_view(&wgpu::TextureViewDescriptor { dimension: Some(D3), ..Default::default() });
        let atlas = texture(
            &device,
            "ui atlas",
            ATLAS_SIZE,
            ATLAS_SIZE,
            wgpu::TextureFormat::R8Unorm,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let ui_capacity = 16384;
        let ui_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui vertices"),
            size: ui_capacity * std::mem::size_of::<UiVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ui_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui"),
            layout: &ui_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: post_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view(&atlas)) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&linear_sampler) },
            ],
        });
        let layouts =
            Layouts { scene: scene_layout, shadow: shadow_layout, shafts: shafts_layout, bloom: bloom_layout, post: post_layout, scene_pipeline: scene_pl };
        // placeholders until `rebind` makes the real ones below
        let placeholder =
            |l: &wgpu::BindGroupLayout| device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("placeholder"), layout: l, entries: &[] });
        let empty = layout("empty", &[]);
        let binds = Binds {
            scene: placeholder(&empty),
            mirror: placeholder(&empty),
            shadow: placeholder(&empty),
            shafts: placeholder(&empty),
            post: placeholder(&empty),
            ui: ui_bind,
            bloom: Vec::new(),
        };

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
            hdr,
            scene_format,
            anisotropic,
            targets,
            shadow,
            shadow_size,
            globals,
            mirror_globals,
            post_buffer,
            layouts,
            binds,
            shader,
            pipelines,
            fixed,
            shadow_sampler,
            linear_sampler,
            material_sampler,
            materials,
            materials_pending: Some(quality.textures),
            mask,
            mask_params,
            lut,
            lut_view,
            look,
            blank,
            atlas,
            atlas_version: 0,
            ui_buffer,
            ui_capacity,
            meshes: HashMap::new(),
            statics: Batch::default(),
            dynamic: Batch::default(),
            views: [Frustum::new(Mat4::IDENTITY); 3],
            lighting: Lighting::default(),
            last_cpu_ms: 0.0,
            statics_drawn: [0; 3],
            statics_total: 0,
            draw_calls: 0,
            triangles: [0; 2],
            drawn: std::cell::Cell::new([0; 3]),
            calls: std::cell::Cell::new((0, [0; 2])),
        };
        r.rebind();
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

    fn make_targets(device: &wgpu::Device, width: u32, height: u32, q: Quality, format: wgpu::TextureFormat) -> Targets {
        let s = q.render_scale.clamp(0.25, 1.0);
        let (w, h) = (((width as f32 * s).round() as u32).max(1), ((height as f32 * s).round() as u32).max(1));
        let scene = view(&texture(device, "scene", w, h, format, 1, RT));
        let msaa = (q.msaa > 1).then(|| view(&texture(device, "msaa", w, h, format, q.msaa, wgpu::TextureUsages::RENDER_ATTACHMENT)));
        let depth = view(&texture(device, "depth", w, h, DEPTH_FORMAT, q.msaa.max(1), wgpu::TextureUsages::RENDER_ATTACHMENT));
        let mirror = q.reflections.then(|| {
            let (mw, mh) = ((w / 2).max(1), (h / 2).max(1));
            MirrorTarget {
                color: view(&texture(device, "reflection", mw, mh, format, 1, RT)),
                depth: view(&texture(device, "reflection depth", mw, mh, DEPTH_FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT)),
                width: mw,
                height: mh,
            }
        });
        let shafts = (q.volumetric > 0).then(|| view(&texture(device, "light shafts", w.div_ceil(4), h.div_ceil(4), HDR_FORMAT, 1, RT)));
        let mut bloom = Vec::new();
        if q.bloom {
            let (mut bw, mut bh) = ((w / 2).max(1), (h / 2).max(1));
            for _ in 0..BLOOM_LEVELS {
                bloom.push((view(&texture(device, "bloom", bw, bh, format, 1, RT)), bw, bh));
                if bw <= 8 || bh <= 8 {
                    break;
                }
                bw = (bw / 2).max(1);
                bh = (bh / 2).max(1);
            }
        }
        Targets { scene, msaa, depth, width: w, height: h, mirror, shafts, bloom }
    }

    /// The shadow map. With shadows off it's a 1x1 map cleared to "far", so everything reads as lit.
    fn make_shadow(device: &wgpu::Device, queue: &wgpu::Queue, size: u32) -> (wgpu::TextureView, u32) {
        let s = if size == 0 { 1 } else { size.clamp(256, 4096) };
        let v = view(&texture(device, "shadow", s, s, DEPTH_FORMAT, 1, RT));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("clear shadow") });
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &v,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        queue.submit(Some(encoder.finish()));
        (v, if size == 0 { 0 } else { s })
    }

    /// The surface texture arrays: the decoded sets, or flat stand-ins (until they are decoded, or with textures off).
    fn upload_materials(device: &wgpu::Device, queue: &wgpu::Queue, set: Option<&MaterialSet>) -> Materials {
        let layers = MATERIALS.len() as u32;
        let (size, mips) = set.map(|s| (s.size, s.mips())).unwrap_or((1, 1));
        let flat_albedo = [188u8, 188, 188, 255].repeat(layers as usize);
        let flat_nrh = [128u8, 128, 166, 255].repeat(layers as usize);
        let make = |label: &str, format: wgpu::TextureFormat, levels: &[Vec<u8>]| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            for (mip, data) in levels.iter().enumerate() {
                let s = (size >> mip).max(1);
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: mip as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    data,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(s * 4), rows_per_image: Some(s) },
                    wgpu::Extent3d { width: s, height: s, depth_or_array_layers: layers },
                );
            }
            tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
        };
        match set {
            Some(s) => Materials {
                albedo: make("albedo", wgpu::TextureFormat::Rgba8UnormSrgb, &s.albedo),
                nrh: make("normal roughness", wgpu::TextureFormat::Rgba8Unorm, &s.nrh),
                means: s.means.clone(),
                size: s.size,
            },
            None => Materials {
                albedo: make("albedo", wgpu::TextureFormat::Rgba8UnormSrgb, &[flat_albedo]),
                nrh: make("normal roughness", wgpu::TextureFormat::Rgba8Unorm, &[flat_nrh]),
                means: vec![[0.5; 3]; layers as usize],
                size: 0,
            },
        }
    }

    fn upload_mask(device: &wgpu::Device, queue: &wgpu::Queue, m: &GroundMask) -> (wgpu::TextureView, [f32; 4]) {
        let tex = texture(
            device,
            "ground mask",
            m.size,
            m.size,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &m.texels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(m.size * 4), rows_per_image: Some(m.size) },
            wgpu::Extent3d { width: m.size, height: m.size, depth_or_array_layers: 1 },
        );
        (view(&tex), [m.origin[0], m.origin[1], m.texel, m.size as f32])
    }

    fn write_lut(queue: &wgpu::Queue, lut: &wgpu::Texture, look: &Look) {
        let n = grade::LUT_SIZE;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: lut, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &grade::build_lut(look),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 4), rows_per_image: Some(n) },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: n },
        );
    }

    /// Remakes every bind group from the current targets and textures.
    fn rebind(&mut self) {
        let d = &self.device;
        let scene_group = |globals: &wgpu::Buffer, refl: &wgpu::TextureView| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("scene"),
                layout: &self.layouts.scene,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.shadow) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.shadow_sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.materials.albedo) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.materials.nrh) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.material_sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(refl) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.linear_sampler) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&self.mask) },
                ],
            })
        };
        let t = &self.targets;
        let shadow = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow"),
            layout: &self.layouts.shadow,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.materials.nrh) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.material_sampler) },
            ],
        });
        let scene = scene_group(&self.globals, t.mirror.as_ref().map(|m| &m.color).unwrap_or(&self.blank));
        // the reflection pass can't read the texture it draws into
        let mirror = scene_group(&self.mirror_globals, &self.blank);
        let shafts = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shafts"),
            layout: &self.layouts.shafts,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&t.scene) }],
        });
        let post = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.layouts.post,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.post_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&t.scene) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.linear_sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(t.bloom.first().map(|b| &b.0).unwrap_or(&self.blank)) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(t.shafts.as_ref().unwrap_or(&self.blank)) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.lut_view) },
            ],
        });
        // bloom: halve the scene level by level, then add each smaller level onto the next larger one
        let pass = |src: &wgpu::TextureView, sw: u32, sh: u32, first: bool| {
            let u =
                BloomUniform { texel: [1.0 / sw as f32, 1.0 / sh as f32, BLOOM_THRESHOLD, BLOOM_KNEE], mode: [if first { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0] };
            let buffer = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("bloom"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom"),
                layout: &self.layouts.bloom,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.linear_sampler) },
                ],
            })
        };
        let mut bloom = Vec::new();
        if !t.bloom.is_empty() {
            bloom.push((pass(&t.scene, t.width, t.height, true), 0, false));
            for i in 1..t.bloom.len() {
                let (v, w, h) = &t.bloom[i - 1];
                bloom.push((pass(v, *w, *h, false), i, false));
            }
            for i in (1..t.bloom.len()).rev() {
                let (v, w, h) = &t.bloom[i];
                bloom.push((pass(v, *w, *h, false), i - 1, true));
            }
        }
        self.binds.scene = scene;
        self.binds.mirror = mirror;
        self.binds.shadow = shadow;
        self.binds.shafts = shafts;
        self.binds.post = post;
        self.binds.bloom = bloom;
    }

    /// The graphics adapter in use, such as "llvmpipe (Vulkan)".
    pub fn adapter(&self) -> String {
        format!("{} ({:?})", self.adapter_info.name, self.adapter_info.backend)
    }

    /// What this device runs, for reports: "HDR, 4x MSAA, anisotropic".
    pub fn features(&self) -> String {
        let mut f = vec![if self.hdr { "HDR" } else { "8-bit fallback" }.to_string()];
        if self.max_msaa > 1 {
            f.push(format!("{}x MSAA", self.max_msaa));
        }
        if self.anisotropic {
            f.push("anisotropic".into());
        }
        f.join(", ")
    }

    /// True when the scene renders in high dynamic range (bloom, light shafts and reflections are available).
    pub fn hdr(&self) -> bool {
        self.hdr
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
        q.volumetric = if self.hdr { q.volumetric.min(32) } else { 0 };
        q.bloom &= self.hdr;
        q.reflections &= self.hdr;
        q.grass = q.grass.min(256);
        q.textures = match q.textures {
            0 => 0,
            1..=191 => 128,
            192..=383 => 256,
            _ => 512,
        };
        if q == self.quality {
            return;
        }
        let old = self.quality;
        self.quality = q;
        if q.msaa != old.msaa {
            self.pipelines = make_pipelines(&self.device, &self.shader, &self.layouts.scene_pipeline, self.scene_format, q.msaa);
        }
        let targets = q.msaa != old.msaa
            || (q.render_scale - old.render_scale).abs() > 1e-4
            || q.reflections != old.reflections
            || (q.volumetric > 0) != (old.volumetric > 0)
            || q.bloom != old.bloom;
        if targets {
            self.targets = Self::make_targets(&self.device, self.width, self.height, q, self.scene_format);
        }
        if q.shadow_size != old.shadow_size {
            let (v, size) = Self::make_shadow(&self.device, &self.queue, q.shadow_size);
            self.shadow = v;
            self.shadow_size = size;
        }
        if q.textures != self.materials.size {
            if q.textures == 0 {
                self.materials = Self::upload_materials(&self.device, &self.queue, None);
                self.materials_pending = None;
            } else {
                self.materials_pending = Some(q.textures);
            }
        } else {
            self.materials_pending = None;
        }
        self.rebind();
    }

    /// Picks the colour grade.
    pub fn set_look(&mut self, look: &Look) {
        if *look != self.look {
            self.look = *look;
            Self::write_lut(&self.queue, &self.lut, look);
        }
    }

    fn load_materials(&mut self, size: u32) {
        match materials::load(size) {
            Ok(set) => self.materials = Self::upload_materials(&self.device, &self.queue, Some(&set)),
            Err(e) => {
                // plain colours still work
                log_error(&format!("surface textures didn't load: {e}"));
                self.materials = Self::upload_materials(&self.device, &self.queue, None);
            }
        }
        self.rebind();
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
        self.targets = Self::make_targets(&self.device, width, height, self.quality, self.scene_format);
        self.rebind();
    }

    fn add_mesh(&mut self, key: MeshKey, (vertices, indices): (Vec<MeshVertex>, Vec<u32>)) {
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
        let (lo, hi) = vertices.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(lo, hi), v| {
            let p = Vec3::from(v.pos);
            (lo.min(p), hi.max(p))
        });
        let (lo, hi) = if lo.cmple(hi).all() { (lo, hi) } else { (Vec3::ZERO, Vec3::ZERO) };
        self.meshes.insert(key, Mesh { vertices: v, indices: i, count: indices.len() as u32, lo, hi });
    }

    /// Replaces the game's own meshes: `Shape::Mesh(i)` draws `meshes[i]`. Items whose mesh isn't there are skipped.
    pub fn set_meshes(&mut self, meshes: &[MeshData]) {
        self.meshes.retain(|k, _| !matches!(k, MeshKey::Custom(_)));
        for (i, m) in meshes.iter().enumerate().take(u16::MAX as usize) {
            if !m.indices.is_empty() {
                self.add_mesh(MeshKey::Custom(i as u16), (m.vertices.clone(), m.indices.clone()));
            }
        }
    }

    fn key_of(&mut self, shape: Shape) -> MeshKey {
        match shape {
            Shape::Mesh(i) => MeshKey::Custom(i),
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
        // grouped by mesh and square (row by row, so squares side by side in view draw as one run), the scenery and
        // the frame's own items (people, props, the breakable walls) alike; anything wider than a square goes in a
        // group of its own
        type Groups = HashMap<(MeshKey, i32, i32), (Vec<Instance>, Vec3, Vec3)>;
        let mut opaque: Groups = HashMap::new();
        let mut cut: Groups = HashMap::new();
        let mut clear: Groups = HashMap::new();
        for it in items {
            let key = self.key_of(it.shape);
            let Some(mesh) = self.meshes.get(&key) else { continue };
            // the mesh's box, scaled, turned and moved: its centre goes where the item's does, and its half size is
            // what the turned box reaches along each world axis (and the wind's sway on top)
            let c = it.position + it.rotation * ((mesh.lo + mesh.hi) * 0.5 * it.scale);
            let h = (mesh.hi - mesh.lo) * 0.5 * it.scale.abs();
            let m = glam::Mat3::from_quat(it.rotation);
            let reach = Vec3::new(m.row(0).abs().dot(h), m.row(1).abs().dot(h), m.row(2).abs().dot(h)) + Vec3::splat(if it.sway > 0.0 { 0.6 } else { 0.05 });
            let wide = !(reach.x <= CHUNK * 0.5 && reach.z <= CHUNK * 0.5 && c.is_finite());
            let (cz, cx) = if wide { (i32::MAX, i32::MAX) } else { ((c.z / CHUNK).floor() as i32, (c.x / CHUNK).floor() as i32) };
            let (lo, hi) =
                if c.is_finite() && reach.is_finite() { (c - reach, c + reach) } else { (Vec3::splat(f32::NEG_INFINITY), Vec3::splat(f32::INFINITY)) };
            let into = if it.tex == TexMap::Cutout {
                &mut cut
            } else if it.clear() {
                &mut clear
            } else {
                &mut opaque
            };
            let g = into.entry((key, cz, cx)).or_insert_with(|| (Vec::new(), Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)));
            g.0.push(it.instance());
            g.1 = g.1.min(lo);
            g.2 = g.2.max(hi);
        }
        let mut all: Vec<Instance> = Vec::with_capacity(items.len());
        let order = |map: Groups, all: &mut Vec<Instance>| {
            let mut keys: Vec<(MeshKey, i32, i32)> = map.keys().copied().collect();
            keys.sort();
            let mut out = Vec::new();
            for k in keys {
                let (list, lo, hi) = &map[&k];
                out.push(Run { key: k.0, first: all.len() as u64, count: list.len() as u32, lo: *lo, hi: *hi });
                all.extend_from_slice(list);
            }
            out
        };
        let groups = order(opaque, &mut all);
        let cut_groups = order(cut, &mut all);
        let clear_groups = order(clear, &mut all);
        if into_static {
            self.statics_total = all.len() as u32;
        }
        let batch = if into_static { &mut self.statics } else { &mut self.dynamic };
        batch.groups = groups;
        batch.cut_groups = cut_groups;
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
    /// frame's own items. Grass grows on its lawns and litter gathers on its paving.
    pub fn set_static(&mut self, items: &[DrawItem]) {
        self.fill_batch(items, true);
        let (mask, params) = Self::upload_mask(&self.device, &self.queue, &GroundMask::build(items));
        self.mask = mask;
        self.mask_params = params;
        self.rebind();
    }

    fn write_uniforms(&mut self, frame: &Frame) {
        // camera and sun (glam's older matrix helpers, which match wgpu's 0..1 depth range)
        let camera = &frame.camera;
        let q = self.quality;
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
        let mirror_flip = Mat4::from_cols_array_2d(&[[1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 2.0 * PLANE_Y, 0.0, 1.0]]);
        self.views = [Frustum::new(view_proj), Frustum::new(light_proj * light_view), Frustum::new(view_proj * mirror_flip)];
        let l = &self.lighting;
        let mut light_pos = [[0.0; 4]; MAX_LIGHTS];
        let mut light_color = [[0.0; 4]; MAX_LIGHTS];
        let n = frame.lights.len().min(q.lights as usize);
        for (k, pl) in frame.lights.iter().take(n).enumerate() {
            light_pos[k] = [pl.position.x, pl.position.y, pl.position.z, pl.radius.max(0.1)];
            light_color[k] = [pl.color[0], pl.color[1], pl.color[2], 0.0];
        }
        let mut pushers = [[0.0; 4]; MAX_PUSHERS];
        let mut near: Vec<&(Vec3, f32)> = frame.pushers.iter().collect();
        near.sort_by(|a, b| a.0.distance_squared(camera.eye).total_cmp(&b.0.distance_squared(camera.eye)));
        for (k, (p, r)) in near.into_iter().take(MAX_PUSHERS).enumerate() {
            pushers[k] = [p.x, p.y, p.z, *r];
        }
        // the grass grid sits a little ahead of the camera, where the eye looks
        let half = q.grass as f32 * GRASS_CELL * 0.5;
        let ahead = Vec3::new(camera.target.x - camera.eye.x, 0.0, camera.target.z - camera.eye.z).normalize_or_zero();
        let mid = Vec3::new(camera.eye.x, 0.0, camera.eye.z) + ahead * half * 0.4;
        let grid = [((mid.x - half) / GRASS_CELL).floor() * GRASS_CELL, ((mid.z - half) / GRASS_CELL).floor() * GRASS_CELL];
        let mut layers = [[0.0; 4]; LAYERS];
        let mut layer_params = [[0.0; 4]; LAYERS];
        for (k, m) in MATERIALS.iter().enumerate() {
            let mean = self.materials.means.get(k).copied().unwrap_or([0.5; 3]);
            layers[k] = [mean[0], mean[1], mean[2], 1.0 / m.repeat_m];
            layer_params[k] = [m.normal_strength, m.roughness_scale, m.metallic, 0.0];
        }
        let (tw, th) = (self.targets.width as f32, self.targets.height as f32);
        let wind = Vec3::new(l.wind[0], 0.0, l.wind[1]).normalize_or_zero();
        let mut g = Globals {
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
            info: [n as f32, if self.shadow_size > 0 { 1.0 } else { 0.0 }, if self.materials.size > 0 { 1.0 } else { 0.0 }, l.wetness.clamp(0.0, 1.0)],
            misc: [if self.targets.mirror.is_some() { 1.0 } else { 0.0 }, PLANE_Y, 0.0, if self.hdr { 0.0 } else { 1.0 }],
            screen: [tw, th, 1.0 / tw, 1.0 / th],
            wind: [wind.x, wind.z, l.wind_strength, GRASS_CELL],
            grass: [grid[0], grid[1], q.grass as f32, half],
            mask: self.mask_params,
            vol: [q.volumetric as f32, SHAFT_RANGE, l.haze, l.haze_height.max(1.0)],
            light_pos,
            light_color,
            pushers,
            layers,
            layer_params,
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        if let Some(m) = &self.targets.mirror {
            // the same camera looking at the world mirrored in the plane y = PLANE_Y
            let mirror = Mat4::from_cols_array_2d(&[[1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 2.0 * PLANE_Y, 0.0, 1.0]]);
            let vp = view_proj * mirror;
            g.view_proj = vp.to_cols_array_2d();
            g.inv_view_proj = vp.inverse().to_cols_array_2d();
            g.camera_pos = [camera.eye.x, 2.0 * PLANE_Y - camera.eye.y, camera.eye.z, 1.0];
            g.misc[2] = 1.0;
            let (mw, mh) = (m.width as f32, m.height as f32);
            g.screen = [mw, mh, 1.0 / mw, 1.0 / mh];
            self.queue.write_buffer(&self.mirror_globals, 0, bytemuck::bytes_of(&g));
        }
        let p = &frame.post;
        let manual = if self.output_format.is_srgb() { 0.0 } else { 1.0 };
        let pu = PostUniform {
            out: [manual, self.width as f32, self.height as f32, if self.hdr { 0.0 } else { 1.0 }],
            a: [p.saturation, p.contrast, p.vignette, frame.time],
            tint: [p.tint[0], p.tint[1], p.tint[2], p.tint_amount],
            flash: [p.flash[0], p.flash[1], p.flash[2], p.flash_amount],
            fx: [p.hue_shift, p.wobble, p.glitch, p.grey],
            comp: [
                if self.targets.bloom.is_empty() { 0.0 } else { BLOOM_STRENGTH },
                if self.targets.shafts.is_some() { 1.0 } else { 0.0 },
                p.exposure.max(0.0),
                0.0,
            ],
            lut: [grade::EV_MIN, grade::EV_RANGE, grade::LUT_SIZE as f32, 0.0],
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

    /// Draws a batch's runs that the view can take in; runs of one mesh that follow on in the buffer go as one draw.
    fn draw_batch(&self, pass: &mut wgpu::RenderPass<'_>, batch: &Batch, which: Group, view: View) {
        let Some(buffer) = &batch.buffer else { return };
        let stride = std::mem::size_of::<Instance>() as u64;
        let groups = match which {
            Group::Opaque => &batch.groups,
            Group::Cut => &batch.cut_groups,
            Group::Clear => &batch.clear_groups,
        };
        let sight = &self.views[view as usize];
        let scenery = std::ptr::eq(batch, &self.statics) as usize;
        let mut drawn = 0u32;
        let mut go = |key: MeshKey, first: u64, end: u64| {
            let Some(mesh) = self.meshes.get(&key) else { return };
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(first * stride..end * stride));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.count, 0, 0..(end - first) as u32);
            drawn += (end - first) as u32;
            let (n, mut tris) = self.calls.get();
            tris[1 - scenery] += (mesh.count / 3) as u64 * (end - first);
            self.calls.set((n + 1, tris));
        };
        let mut open: Option<(MeshKey, u64, u64)> = None;
        for r in groups.iter().filter(|r| sight.sees(r.lo, r.hi)) {
            match &mut open {
                Some((key, _, end)) if *key == r.key && *end == r.first => *end += r.count as u64,
                _ => {
                    if let Some((key, first, end)) = open.take() {
                        go(key, first, end);
                    }
                    open = Some((r.key, r.first, r.first + r.count as u64));
                }
            }
        }
        if let Some((key, first, end)) = open {
            go(key, first, end);
        }
        if std::ptr::eq(batch, &self.statics) {
            let mut d = self.drawn.get();
            d[view as usize] += drawn;
            self.drawn.set(d);
        }
    }

    fn encode(&mut self, frame: &Frame, output: &wgpu::TextureView) -> wgpu::CommandEncoder {
        self.drawn.set([0; 3]);
        self.calls.set((0, [0; 2]));
        if let Some(size) = self.materials_pending.take() {
            self.load_materials(size);
        }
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
            pass.set_pipeline(&self.fixed.shadow);
            pass.set_bind_group(0, &self.binds.shadow, &[]);
            self.draw_batch(&mut pass, &self.statics, Group::Opaque, View::Sun);
            self.draw_batch(&mut pass, &self.dynamic, Group::Opaque, View::Sun);
            pass.set_pipeline(&self.fixed.shadow_cut);
            self.draw_batch(&mut pass, &self.statics, Group::Cut, View::Sun);
            self.draw_batch(&mut pass, &self.dynamic, Group::Cut, View::Sun);
        }
        if let Some(m) = &self.targets.mirror {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("reflections"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &m.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &m.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.binds.mirror, &[]);
            pass.set_pipeline(&self.fixed.mirror_sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.fixed.mirror_main);
            self.draw_batch(&mut pass, &self.statics, Group::Opaque, View::Mirror);
            self.draw_batch(&mut pass, &self.dynamic, Group::Opaque, View::Mirror);
            pass.set_pipeline(&self.fixed.mirror_cut);
            self.draw_batch(&mut pass, &self.statics, Group::Cut, View::Mirror);
            self.draw_batch(&mut pass, &self.dynamic, Group::Cut, View::Mirror);
        }
        {
            let (target, resolve) = match &self.targets.msaa {
                Some(m) => (m, Some(&self.targets.scene)),
                None => (&self.targets.scene, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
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
            pass.set_bind_group(0, &self.binds.scene, &[]);
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.pipelines.main);
            self.draw_batch(&mut pass, &self.statics, Group::Opaque, View::Camera);
            self.draw_batch(&mut pass, &self.dynamic, Group::Opaque, View::Camera);
            pass.set_pipeline(&self.pipelines.cutout);
            self.draw_batch(&mut pass, &self.statics, Group::Cut, View::Camera);
            self.draw_batch(&mut pass, &self.dynamic, Group::Cut, View::Camera);
            if self.quality.grass > 0 {
                pass.set_pipeline(&self.pipelines.grass);
                pass.draw(0..BLADE_VERTICES, 0..self.quality.grass * self.quality.grass);
                pass.set_pipeline(&self.pipelines.litter);
                pass.draw(0..6, 0..LITTER_CELLS * LITTER_CELLS);
            }
            pass.set_pipeline(&self.pipelines.clear);
            self.draw_batch(&mut pass, &self.statics, Group::Clear, View::Camera);
            self.draw_batch(&mut pass, &self.dynamic, Group::Clear, View::Camera);
        }
        if let Some(v) = &self.targets.shafts {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("light shafts"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: v,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.fixed.shafts);
            pass.set_bind_group(0, &self.binds.scene, &[]);
            pass.set_bind_group(1, &self.binds.shafts, &[]);
            pass.draw(0..3, 0..1);
        }
        for (group, level, up) in &self.binds.bloom {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.bloom[*level].0,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: if *up { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) }, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(if *up { &self.fixed.bloom_up } else { &self.fixed.bloom_down });
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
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
            pass.set_pipeline(&self.fixed.post);
            pass.set_bind_group(0, &self.binds.post, &[]);
            pass.draw(0..3, 0..1);
            if ui_count > 0 {
                pass.set_pipeline(&self.fixed.ui);
                pass.set_bind_group(0, &self.binds.ui, &[]);
                pass.set_vertex_buffer(0, self.ui_buffer.slice(..ui_count as u64 * std::mem::size_of::<UiVertex>() as u64));
                pass.draw(0..ui_count, 0..1);
            }
        }
        self.statics_drawn = self.drawn.get();
        (self.draw_calls, self.triangles) = self.calls.get();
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

fn log_error(msg: &str) {
    #[cfg(target_arch = "wasm32")]
    web_sys::console::error_1(&msg.into());
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{msg}");
}

fn vx(pos: [f32; 3], normal: [f32; 3]) -> MeshVertex {
    MeshVertex::new(pos.into(), normal.into())
}

/// A unit cube centred on the origin, flat-shaded.
fn cube() -> (Vec<MeshVertex>, Vec<u32>) {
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
            v.push(vx(p.into(), n.into()));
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
fn faces_mesh(faces: &[Vec<[f32; 3]>]) -> (Vec<MeshVertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for f in faces {
        let (a, b, c) = (Vec3::from(f[0]), Vec3::from(f[1]), Vec3::from(f[2]));
        let n = (b - a).cross(c - a).normalize();
        let base = v.len() as u32;
        for p in f {
            v.push(vx(*p, n.into()));
        }
        for k in 1..f.len() as u32 - 1 {
            idx.extend_from_slice(&[base, base + k, base + k + 1]);
        }
    }
    (v, idx)
}

/// The roof prism (see [`Shape::Wedge`]).
fn wedge() -> (Vec<MeshVertex>, Vec<u32>) {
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
fn sphere(radius: f32, segments: u32, rings: u32) -> (Vec<MeshVertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for r in 0..=rings {
        let phi = std::f32::consts::PI * r as f32 / rings as f32;
        for s in 0..=segments {
            let theta = std::f32::consts::TAU * s as f32 / segments as f32;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            v.push(vx((n * radius).into(), n.into()));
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
fn cylinder(bottom: f32, top: f32, segments: u32) -> (Vec<MeshVertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    // side: smooth normals that lean with the slope
    let slope = bottom - top;
    for s in 0..=segments {
        let theta = std::f32::consts::TAU * s as f32 / segments as f32;
        let (c, sn) = (theta.cos(), theta.sin());
        let n = Vec3::new(c, slope, sn).normalize();
        v.push(vx([c * bottom, -0.5, sn * bottom], n.into()));
        v.push(vx([c * top, 0.5, sn * top], n.into()));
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
        v.push(vx([0.0, y, 0.0], [0.0, ny, 0.0]));
        for s in 0..=segments {
            let theta = std::f32::consts::TAU * s as f32 / segments as f32;
            v.push(vx([theta.cos() * r, y, theta.sin() * r], [0.0, ny, 0.0]));
        }
        for s in 0..segments {
            let (a, b) = (center + 1 + s, center + 2 + s);
            if ny > 0.0 { idx.extend_from_slice(&[center, b, a]) } else { idx.extend_from_slice(&[center, a, b]) }
        }
    }
    (v, idx)
}

/// A capsule along Y: two half-spheres joined by a cylinder.
fn capsule(half_height: f32, radius: f32, segments: u32, cap_rings: u32) -> (Vec<MeshVertex>, Vec<u32>) {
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
            v.push(vx((n * radius + Vec3::new(0.0, y_off, 0.0)).into(), n.into()));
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

    /// A view keeps what's in front of the camera within its range and drops what's behind it, beside it or past
    /// the far plane; the frame's own items, with no bounds, are always drawn.
    #[test]
    #[allow(deprecated)]
    fn frustum_keeps_what_is_in_view() {
        let view = Mat4::look_at_rh(Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 2.0, -10.0), Vec3::Y);
        let f = Frustum::new(Mat4::perspective_rh(1.0, 16.0 / 9.0, 0.1, 500.0) * view);
        let cube = |x: f32, z: f32| (Vec3::new(x - 1.0, 0.0, z - 1.0), Vec3::new(x + 1.0, 2.0, z + 1.0));
        let sees = |(lo, hi): (Vec3, Vec3)| f.sees(lo, hi);
        assert!(sees(cube(0.0, -20.0)), "straight ahead");
        assert!(sees(cube(0.0, -499.0)), "just inside the far plane");
        assert!(!sees(cube(0.0, -520.0)), "past the far plane");
        assert!(!sees(cube(0.0, 20.0)), "behind");
        assert!(!sees(cube(60.0, -20.0)), "off to the side");
        assert!(sees(cube(0.0, 0.5)), "around the camera itself");
        assert!(sees((Vec3::splat(f32::NEG_INFINITY), Vec3::splat(f32::INFINITY))), "no bounds");
        // the mirror pass looks up from under the ground: the same world box, the camera mirrored
        let flip = Mat4::from_cols_array_2d(&[[1.0, 0.0, 0.0, 0.0], [0.0, -1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let m = Frustum::new(Mat4::perspective_rh(1.0, 16.0 / 9.0, 0.1, 500.0) * view * flip);
        assert!(m.sees(Vec3::new(-1.0, 0.0, -21.0), Vec3::new(1.0, 2.0, -19.0)), "mirror: ahead");
        assert!(!m.sees(Vec3::new(-1.0, 0.0, 19.0), Vec3::new(1.0, 2.0, 21.0)), "mirror: behind");
    }

    /// Every triangle winds counter-clockwise seen from outside (front faces), or back-face culling would hide it.
    fn faces_point_outward(name: &str, (v, i): (Vec<MeshVertex>, Vec<u32>)) {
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

    /// Every shader module parses and validates (the same checks wgpu runs when it loads them).
    #[test]
    fn shaders_compile() {
        let common = include_str!("common.wgsl");
        let modules = [
            ("scene", format!("{common}\n{}", include_str!("shader.wgsl"))),
            ("shafts", format!("{common}\n{}", include_str!("volume.wgsl"))),
            ("bloom", include_str!("bloom.wgsl").to_string()),
            ("post", include_str!("post.wgsl").to_string()),
            ("ui", include_str!("ui.wgsl").to_string()),
        ];
        for (name, src) in modules {
            let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&src)));
        }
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
