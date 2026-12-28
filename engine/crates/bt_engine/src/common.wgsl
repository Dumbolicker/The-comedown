// Shared by the scene, grass and light-shaft shaders: the frame's uniforms, the textures those passes read, and small
// helpers. The renderer puts this file in front of each of them when it builds the shaders.

struct Globals {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,      // xyz: unit vector toward the sun
    sun_color: vec4<f32>,    // rgb: the sun's light (what a white matte surface facing it shows)
    sky_top: vec4<f32>,
    sky_horizon: vec4<f32>,
    ground: vec4<f32>,
    camera_pos: vec4<f32>,
    fog: vec4<f32>,          // x: fog start, y: fog end (metres), z: shadow map texel size, w: time in seconds
    info: vec4<f32>,         // x: point light count, y: shadows on, z: surface textures on, w: wetness 0..1
    misc: vec4<f32>,         // x: ground reflections on, y: reflection plane height, z: 1 in the reflection pass, w: 1 for an 8-bit scene target
    screen: vec4<f32>,       // xy: size of the target being drawn, zw: its reciprocal
    wind: vec4<f32>,         // xy: wind direction, z: wind strength, w: grass cell size (metres)
    grass: vec4<f32>,        // xy: world xz of the grass grid's first cell, z: cells per side, w: radius where grass fades out
    mask: vec4<f32>,         // xy: world xz of the ground mask's first texel, z: metres per texel, w: texels per side
    vol: vec4<f32>,          // x: light-shaft steps, y: how far they march (metres), z: haze per metre at the ground, w: haze height
    light_pos: array<vec4<f32>, 8>,     // xyz: position, w: radius
    light_color: array<vec4<f32>, 8>,   // rgb: colour times intensity
    pushers: array<vec4<f32>, 8>,       // xyz: something that flattens the grass, w: its radius (0: unused)
    layers: array<vec4<f32>, 21>,       // rgb: the texture's mean colour (linear), w: repeats per metre
    layer_params: array<vec4<f32>, 21>, // x: normal strength, y: roughness scale, z: metallic
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var albedo_tex: texture_2d_array<f32>;
@group(0) @binding(4) var nrh_tex: texture_2d_array<f32>;
@group(0) @binding(5) var mat_sampler: sampler;
@group(0) @binding(6) var refl_tex: texture_2d<f32>;
@group(0) @binding(7) var clamp_sampler: sampler;
@group(0) @binding(8) var mask_tex: texture_2d<f32>;

const PI: f32 = 3.14159265;
// what the sky writes as its distance, for the light shafts
const SKY_DIST: f32 = 1000.0;

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), u.x), mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

// One shadow-map tap. Outside the map, or with shadows off, everything is lit.
fn sun_tap(light_clip: vec4<f32>, bias: f32) -> f32 {
    let p = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(p.x * 0.5 + 0.5, -p.y * 0.5 + 0.5);
    let lit = textureSampleCompareLevel(shadow_map, shadow_sampler, uv, p.z - bias);
    let outside = uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || p.z > 1.0 || g.info.y < 0.5;
    return select(lit, 1.0, outside);
}

// Nine taps (3x3 percentage-closer filtering) for soft shadow edges.
fn sun_visibility(light_clip: vec4<f32>, n_dot_l: f32) -> f32 {
    let p = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(p.x * 0.5 + 0.5, -p.y * 0.5 + 0.5);
    let bias = mix(0.003, 0.0008, n_dot_l);
    let texel = g.fog.z;
    var lit = 0.0;
    for (var x = -1; x <= 1; x = x + 1) {
        for (var y = -1; y <= 1; y = y + 1) {
            lit = lit + textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel, p.z - bias);
        }
    }
    let outside = uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || p.z > 1.0 || g.info.y < 0.5;
    return select(lit / 9.0, 1.0, outside);
}

// The sky's light from a direction (no sun disc): the gradient above the horizon, the ground below it.
fn sky_gradient(dir: vec3<f32>) -> vec3<f32> {
    let up = mix(g.sky_horizon.rgb, g.sky_top.rgb, clamp(dir.y * 2.5, 0.0, 1.0));
    let down = mix(g.sky_horizon.rgb, g.ground.rgb * 0.8, clamp(-dir.y * 3.0, 0.0, 1.0));
    return select(down, up, dir.y >= 0.0);
}

// Distance fog toward the horizon colour (the far haze).
fn fogged(c: vec3<f32>, dcam: f32) -> vec3<f32> {
    let f = clamp((dcam - g.fog.x) / (g.fog.y - g.fog.x), 0.0, 1.0);
    return mix(c, g.sky_horizon.rgb, f * f);
}

// The 8-bit fallback target stores x / (1 + x), which the post pass undoes; a float target stores light as is.
fn encode_target(c: vec3<f32>) -> vec3<f32> {
    let k = max(c, vec3<f32>(0.0));
    return select(k, k / (1.0 + k), g.misc.w > 0.5);
}
