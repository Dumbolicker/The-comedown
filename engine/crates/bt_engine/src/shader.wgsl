// Borrowed Time engine: one sun with soft shadows, up to 8 point lights, a sky/ground ambient, procedural surface
// patterns (brick, siding, asphalt, grass, shingles, planks, tile, metal), a little specular, and distance fog.

struct Globals {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,      // xyz: unit vector toward the sun
    sun_color: vec4<f32>,
    sky_top: vec4<f32>,
    sky_horizon: vec4<f32>,
    ground: vec4<f32>,
    camera_pos: vec4<f32>,
    fog: vec4<f32>,          // x: fog start, y: fog end (metres), z: shadow map texel size, w: time in seconds
    info: vec4<f32>,         // x: point light count, y: shadows on (1) or off (0)
    light_pos: array<vec4<f32>, 8>,   // xyz position, w radius
    light_color: array<vec4<f32>, 8>, // rgb colour times intensity
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) color: vec4<f32>,
    @location(7) extra: vec4<f32>,   // x: glow (0 lit .. 1 self-lit), y: pattern id
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) light_clip: vec4<f32>,
    @location(4) extra: vec4<f32>,
};

fn model_of(v: VIn) -> mat4x4<f32> {
    return mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
}

@vertex
fn vs_main(v: VIn) -> VOut {
    let m = model_of(v);
    let world = m * vec4<f32>(v.pos, 1.0);
    // The model matrix is translation * rotation * scale, so the normal transform is rotation * (1 / scale).
    let s = max(vec3<f32>(length(v.m0.xyz), length(v.m1.xyz), length(v.m2.xyz)), vec3<f32>(1e-6));
    let rot = mat3x3<f32>(v.m0.xyz / s.x, v.m1.xyz / s.y, v.m2.xyz / s.z);
    var o: VOut;
    o.clip = g.view_proj * world;
    o.world = world.xyz;
    o.normal = normalize(rot * (v.normal / s));
    o.color = v.color;
    o.light_clip = g.light_view_proj * world;
    o.extra = v.extra;
    return o;
}

@vertex
fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return g.light_view_proj * model_of(v) * vec4<f32>(v.pos, 1.0);
}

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
    // outside the shadow map (or with shadows off) everything is lit
    let outside = uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || p.z > 1.0 || g.info.y < 0.5;
    return select(lit / 9.0, 1.0, outside);
}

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

// The surface plane for a pattern: the two world axes across the face, picked by the normal's largest component.
// For walls the second axis is height, so bricks and siding run level.
fn face_uv(world: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let a = abs(n);
    if (a.y >= a.x && a.y >= a.z) {
        return world.xz;
    }
    if (a.x >= a.z) {
        return vec2<f32>(world.z, world.y);
    }
    return vec2<f32>(world.x, world.y);
}

// Multiplier for the base colour (rgb) of a procedural pattern.
fn pattern(id: i32, world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    if (id == 0) {
        return vec3<f32>(1.0);
    }
    let uv = face_uv(world, n);
    let grain = noise2(uv * 9.0) * 0.5 + noise2(uv * 31.0) * 0.5;
    if (id == 1) {
        // brick: 0.25 x 0.085 m courses in running bond, light mortar
        let row = floor(uv.y / 0.085);
        let x = uv.x / 0.25 + 0.5 * (row - 2.0 * floor(row * 0.5));
        let fx = fract(x);
        let fy = fract(uv.y / 0.085);
        let mortar = select(0.0, 1.0, fx < 0.04 || fy < 0.12);
        let tone = 0.86 + 0.22 * hash2(vec2<f32>(floor(x), row));
        return mix(vec3<f32>(tone) * (0.92 + 0.12 * grain), vec3<f32>(1.55, 1.5, 1.4), mortar);
    }
    if (id == 2) {
        // lap siding: 0.16 m boards with a shadow line under each
        let fy = fract(uv.y / 0.16);
        let shade = 0.82 + 0.18 * smoothstep(0.0, 0.25, fy);
        return vec3<f32>(shade * (0.96 + 0.06 * grain));
    }
    if (id == 3) {
        // asphalt or concrete: speckle and slow blotches
        let blotch = noise2(uv * 0.35);
        let speck = hash2(floor(uv * 40.0));
        return vec3<f32>(0.86 + 0.16 * blotch + 0.10 * (speck - 0.5));
    }
    if (id == 4) {
        // grass: clumps of lighter and darker blades
        let clump = noise2(uv * 1.3);
        let blade = noise2(uv * 23.0);
        return vec3<f32>(0.80 + 0.25 * clump, 0.86 + 0.22 * clump + 0.10 * blade, 0.78 + 0.18 * clump) * (0.9 + 0.15 * blade);
    }
    if (id == 5) {
        // shingles: 0.2 m rows, tabs offset row by row
        let row = floor(uv.y / 0.2);
        let x = uv.x / 0.33 + 0.5 * (row - 2.0 * floor(row * 0.5));
        let fx = fract(x);
        let fy = fract(uv.y / 0.2);
        let gap = select(1.0, 0.7, fx < 0.03 || fy < 0.08);
        return vec3<f32>(gap * (0.85 + 0.25 * hash2(vec2<f32>(floor(x), row))) * (0.94 + 0.1 * grain));
    }
    if (id == 6) {
        // planks: 0.14 m boards with grain along them
        let fx = fract(uv.x / 0.14);
        let gap = select(1.0, 0.72, fx < 0.05);
        let board = hash2(vec2<f32>(floor(uv.x / 0.14), 3.0));
        return vec3<f32>(gap * (0.85 + 0.2 * board) * (0.9 + 0.2 * noise2(vec2<f32>(uv.x * 40.0, uv.y * 2.5))));
    }
    if (id == 7) {
        // tile: 0.5 m squares, alternating shade, grout lines
        let c = floor(uv / 0.5);
        let f = fract(uv / 0.5);
        let grout = select(1.0, 0.75, f.x < 0.03 || f.y < 0.03);
        let check = select(0.9, 1.06, (c.x + c.y) - 2.0 * floor((c.x + c.y) * 0.5) > 0.5);
        return vec3<f32>(grout * check);
    }
    if (id == 8) {
        // brushed metal
        return vec3<f32>(0.9 + 0.12 * noise2(vec2<f32>(uv.x * 2.0, uv.y * 90.0)));
    }
    // 9: leaves, dappled
    return vec3<f32>(0.78 + 0.4 * noise2(uv * 6.0)) * (0.9 + 0.2 * noise2(world.xz * 3.0 + world.y));
}

fn shade(i: VOut) -> vec3<f32> {
    let n = normalize(i.normal);
    let l = normalize(g.sun_dir.xyz);
    let n_dot_l = max(dot(n, l), 0.0);
    let lit = sun_visibility(i.light_clip, n_dot_l);
    let base = i.color.rgb * pattern(i32(i.extra.y + 0.5), i.world, n);
    // warm sun, cooler and lighter shadows (sky fill), contact darkening near the ground
    let ambient = mix(g.ground.rgb, g.sky_top.rgb, n.y * 0.5 + 0.5);
    let contact = mix(0.72, 1.0, clamp(i.world.y / 0.6, 0.0, 1.0));
    var light = ambient * 0.62 * contact + g.sun_color.rgb * n_dot_l * lit;
    let count = i32(g.info.x);
    for (var k = 0; k < 8; k = k + 1) {
        if (k >= count) {
            break;
        }
        let lp = g.light_pos[k];
        let d = lp.xyz - i.world;
        let dist = length(d);
        let fall = clamp(1.0 - dist / lp.w, 0.0, 1.0);
        light = light + g.light_color[k].rgb * fall * fall * max(dot(n, d / max(dist, 1e-3)), 0.0);
    }
    var rgb = base * light;
    let view = normalize(g.camera_pos.xyz - i.world);
    let h = normalize(l + view);
    rgb = rgb + g.sun_color.rgb * pow(max(dot(n, h), 0.0), 48.0) * 0.10 * lit;
    // self-lit surfaces (stashes, flames, signs) ignore the lighting
    rgb = mix(rgb, i.color.rgb * 1.6, i.extra.x);
    let dcam = distance(g.camera_pos.xyz, i.world);
    let f = clamp((dcam - g.fog.x) / (g.fog.y - g.fog.x), 0.0, 1.0);
    return mix(rgb, g.sky_horizon.rgb, f * f);
}

@fragment
fn fs_main(i: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(shade(i), 1.0);
}

// Glass, water and flames: premultiplied alpha, drawn after everything solid.
@fragment
fn fs_clear(i: VOut) -> @location(0) vec4<f32> {
    let a = i.color.a;
    return vec4<f32>(shade(i) * a, a);
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    let p = uv * 2.0 - 1.0;
    var o: SkyOut;
    o.clip = vec4<f32>(p, 0.0, 1.0);
    o.ndc = p;
    return o;
}

@fragment
fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let far = g.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - g.camera_pos.xyz);
    var c = mix(g.sky_horizon.rgb, g.sky_top.rgb, clamp(dir.y * 2.5, 0.0, 1.0));
    let s = max(dot(dir, normalize(g.sun_dir.xyz)), 0.0);
    c = c + g.sun_color.rgb * pow(s, 800.0) * 1.5;
    // a few soft clouds
    if (dir.y > 0.0) {
        let p = dir.xz / (dir.y + 0.15) * 3.0 + vec2<f32>(g.fog.w * 0.01, 0.0);
        let cl = smoothstep(0.55, 0.85, noise2(p) * 0.65 + noise2(p * 2.7) * 0.35);
        c = mix(c, vec3<f32>(1.0, 1.0, 1.02), cl * 0.55 * clamp(dir.y * 4.0, 0.0, 1.0));
    }
    return vec4<f32>(c, 1.0);
}
