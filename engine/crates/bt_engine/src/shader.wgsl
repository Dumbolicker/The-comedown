// Borrowed Time engine: the scene. Physically based shading (GGX specular, Lambert diffuse) of instanced meshes with
// photo-sourced surface textures (colour, normal and roughness, projected along the surface's main axes), one sun
// with soft shadows, up to 8 point lights, sky and ground ambient, ground reflections, glowing surfaces, puddles and
// distance fog. Also the reflection pass, the sky, and the grass, flowers and litter grown on the GPU around the
// camera. Writes linear light; the alpha channel carries the distance from the camera for the light shafts.

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) color: vec4<f32>,
    @location(7) extra: vec4<f32>,   // x: glow (0 lit .. 1 self-lit), y: pattern id, z: emission
    @location(8) mat: vec4<f32>,     // x: roughness, y: metallic, z: 1 to map textures in the object's own frame
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) light_clip: vec4<f32>,
    @location(4) extra: vec4<f32>,
    @location(5) mat: vec4<f32>,
    @location(6) tex_pos: vec3<f32>,  // where textures are looked up: world space, or the object's frame (scaled)
    @location(7) tex_n: vec3<f32>,    // the normal in that space
    @location(8) rot0: vec3<f32>,     // that space's x and y axes in world space (identity for world space)
    @location(9) rot1: vec3<f32>,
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
    o.mat = v.mat;
    if (v.mat.z > 0.5) {
        // moving pieces keep their texture as they tumble
        o.tex_pos = v.pos * s;
        o.tex_n = normalize(v.normal / s);
        o.rot0 = rot[0];
        o.rot1 = rot[1];
    } else {
        // scenery lines up across neighbouring boxes
        o.tex_pos = world.xyz;
        o.tex_n = o.normal;
        o.rot0 = vec3<f32>(1.0, 0.0, 0.0);
        o.rot1 = vec3<f32>(0.0, 1.0, 0.0);
    }
    return o;
}

@vertex
fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return g.light_view_proj * model_of(v) * vec4<f32>(v.pos, 1.0);
}

struct Surface {
    albedo: vec3<f32>,
    n: vec3<f32>,
    rough: f32,
    metal: f32,
};

// The plane a texture is projected on for one axis (0 x, 1 y, 2 z) and the side the surface faces (s = +-1):
// columns tangent, bitangent, normal. Walls keep the image upright; the frames are right-handed (T x B = N).
fn axis_frame(axis: i32, s: f32) -> mat3x3<f32> {
    if (axis == 0) {
        return mat3x3<f32>(vec3<f32>(0.0, 0.0, -s), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(s, 0.0, 0.0));
    }
    if (axis == 2) {
        return mat3x3<f32>(vec3<f32>(s, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, s));
    }
    return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, -s), vec3<f32>(0.0, s, 0.0));
}

fn surface(i: VOut, dx: vec3<f32>, dy: vec3<f32>) -> Surface {
    var s: Surface;
    let n_geo = normalize(i.normal);
    s.albedo = i.color.rgb;
    s.n = n_geo;
    s.rough = clamp(i.mat.x, 0.03, 1.0);
    s.metal = clamp(i.mat.y, 0.0, 1.0);
    let id = i32(i.extra.y + 0.5);
    if (id <= 0 || id > 12) {
        return s;
    }
    if (g.info.z > 0.5) {
        let layer = id - 1;
        let lp = g.layers[layer];
        let pp = g.layer_params[layer];
        let tn = normalize(i.tex_n);
        let a = abs(tn);
        var w = a * a;
        w = w * w;
        w = w * w;
        if (id == 5) {
            // shingle rows run along a roof's slope: project them from the sides only
            w.y = select(0.0, 1.0, a.x < 0.05 && a.z < 0.05);
        }
        w = w / max(w.x + w.y + w.z, 1e-5);
        var alb = vec3<f32>(0.0);
        var bump = vec3<f32>(0.0);
        var rough = 0.0;
        for (var ax = 0; ax < 3; ax = ax + 1) {
            let wk = w[ax];
            if (wk > 0.02) {
                let f = axis_frame(ax, select(-1.0, 1.0, tn[ax] >= 0.0));
                let rep = lp.w;
                let uv = vec2<f32>(dot(i.tex_pos, f[0]), -dot(i.tex_pos, f[1])) * rep;
                let gx = vec2<f32>(dot(dx, f[0]), -dot(dx, f[1])) * rep;
                let gy = vec2<f32>(dot(dy, f[0]), -dot(dy, f[1])) * rep;
                let c = textureSampleGrad(albedo_tex, mat_sampler, uv, layer, gx, gy).rgb;
                let t = textureSampleGrad(nrh_tex, mat_sampler, uv, layer, gx, gy).rgb;
                let nt = (t.xy * 2.0 - 1.0) * pp.x;
                alb = alb + c * wk;
                bump = bump + (f[0] * nt.x + f[1] * nt.y) * wk;
                rough = rough + t.z * wk;
            }
        }
        let rot = mat3x3<f32>(i.rot0, i.rot1, cross(i.rot0, i.rot1));
        s.n = normalize(rot * normalize(tn + bump));
        // the texture adds detail; the colour the game asked for stays the average
        s.albedo = i.color.rgb * alb / max(lp.rgb, vec3<f32>(0.02));
        s.rough = clamp(rough * pp.y, 0.03, 1.0);
        s.metal = max(s.metal, pp.z);
    }
    // puddles on level asphalt and concrete near the ground: darker damp rims, then standing water
    if ((id == 3 || id == 10) && g.info.w > 0.0 && n_geo.y > 0.9 && i.world.y < 0.4) {
        let m = noise2(i.world.xz * 0.16 + 3.1) * 0.6 + noise2(i.world.xz * 0.43) * 0.3 + noise2(i.world.xz * 1.7) * 0.1;
        let level = 0.8 - g.info.w * 0.3;
        let damp = smoothstep(level - 0.09, level, m);
        let pool = smoothstep(level, level + 0.015, m);
        s.albedo = s.albedo * mix(1.0, 0.6, damp);
        s.rough = mix(s.rough, mix(s.rough * 0.55, 0.035, pool), damp);
        s.n = normalize(mix(s.n, n_geo, pool));
    }
    return s;
}

// GGX normal distribution.
fn d_ggx(nh: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

// Height-correlated Smith visibility for GGX (Heitz 2014).
fn v_smith(nv: f32, nl: f32, a: f32) -> f32 {
    let a2 = a * a;
    let gv = nl * sqrt(nv * nv * (1.0 - a2) + a2);
    let gl = nv * sqrt(nl * nl * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn f_schlick(f0: vec3<f32>, vh: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vh, 5.0);
}

// Karis' analytic fit of the pre-integrated environment BRDF (the split-sum's second half).
fn env_brdf(f0: vec3<f32>, rough: f32, nv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = rough * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

// Light from direction l whose brightness is what a white matte surface facing it would show.
// The specular part of the last `direct` and `shade` calls: glass puts its reflections over what shows through it
// rather than fading them with it.
var<private> direct_spec: vec3<f32>;
var<private> shade_spec: vec3<f32>;

fn direct(s: Surface, f0: vec3<f32>, diff: vec3<f32>, v: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let nl = dot(s.n, l);
    direct_spec = vec3<f32>(0.0);
    if (nl <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(l + v);
    let nv = max(dot(s.n, v), 1e-4);
    let nh = max(dot(s.n, h), 0.0);
    let vh = max(dot(v, h), 0.0);
    // the sun is not a point: keep highlights from collapsing into single hot pixels
    let a = max(s.rough * s.rough, 0.012);
    let f = f_schlick(f0, vh);
    let spec = d_ggx(nh, a) * v_smith(nv, nl, a) * f;
    direct_spec = PI * spec * nl;
    return (diff * (vec3<f32>(1.0) - f) + PI * spec) * nl;
}

fn shade(i: VOut, dx: vec3<f32>, dy: vec3<f32>) -> vec3<f32> {
    let s = surface(i, dx, dy);
    let n_geo = normalize(i.normal);
    let v = normalize(g.camera_pos.xyz - i.world);
    let l = normalize(g.sun_dir.xyz);
    let f0 = mix(vec3<f32>(0.04), s.albedo, s.metal);
    let diff = s.albedo * (1.0 - s.metal);
    let lit = sun_visibility(i.light_clip, max(dot(n_geo, l), 0.0));
    var c = direct(s, f0, diff, v, l) * g.sun_color.rgb * lit;
    shade_spec = direct_spec * g.sun_color.rgb * lit;
    let count = i32(g.info.x);
    for (var k = 0; k < 8; k = k + 1) {
        if (k >= count) {
            break;
        }
        let lp = g.light_pos[k];
        let d = lp.xyz - i.world;
        let dist = length(d);
        let fall = clamp(1.0 - dist / lp.w, 0.0, 1.0);
        if (fall > 0.0) {
            c = c + direct(s, f0, diff, v, d / max(dist, 1e-3)) * g.light_color[k].rgb * (fall * fall);
            shade_spec = shade_spec + direct_spec * g.light_color[k].rgb * (fall * fall);
        }
    }
    // ambient: sky above, ground below, darker right at the ground
    let contact = mix(0.72, 1.0, clamp(i.world.y / 0.6, 0.0, 1.0));
    let amb = mix(g.ground.rgb, mix(g.sky_horizon.rgb, g.sky_top.rgb, 0.6), s.n.y * 0.5 + 0.5) * 0.7 * contact;
    let nv = max(dot(s.n, v), 1e-4);
    let spec_w = env_brdf(f0, s.rough, nv);
    c = c + diff * amb * (vec3<f32>(1.0) - spec_w);
    // reflections: the sky (blurrier the rougher the surface), or the reflection pass on level ground
    let r = reflect(-v, s.n);
    let avg_sky = mix(g.sky_horizon.rgb, g.sky_top.rgb, 0.5) * 0.8;
    var env = mix(sky_gradient(r), avg_sky, s.rough * s.rough);
    if (g.misc.x > 0.5 && g.misc.z < 0.5) {
        let near = 1.0 - smoothstep(0.08, 0.35, abs(i.world.y - g.misc.y));
        let level = smoothstep(0.85, 0.97, n_geo.y);
        let sharp = 1.0 - smoothstep(0.3, 0.6, s.rough);
        let wp = near * level * sharp;
        if (wp > 0.001) {
            let uv = i.clip.xy * g.screen.zw + (s.n.xz - n_geo.xz) * 0.08;
            let blur = s.rough * s.rough * 0.05;
            var pc = textureSampleLevel(refl_tex, clamp_sampler, uv, 0.0).rgb * 0.4;
            pc = pc + textureSampleLevel(refl_tex, clamp_sampler, uv + vec2<f32>(blur, blur * 0.6), 0.0).rgb * 0.15;
            pc = pc + textureSampleLevel(refl_tex, clamp_sampler, uv + vec2<f32>(-blur, blur * 0.6), 0.0).rgb * 0.15;
            pc = pc + textureSampleLevel(refl_tex, clamp_sampler, uv + vec2<f32>(blur * 0.6, -blur), 0.0).rgb * 0.15;
            pc = pc + textureSampleLevel(refl_tex, clamp_sampler, uv + vec2<f32>(-blur * 0.6, -blur), 0.0).rgb * 0.15;
            env = mix(env, pc, wp);
        }
    }
    let spec_occ = contact * mix(0.55, 1.0, lit);
    c = c + env * spec_w * spec_occ;
    shade_spec = shade_spec + env * spec_w * spec_occ;
    // self-lit surfaces (stashes, smoke, signs) partly ignore the lighting; emissive ones give off light of their own
    let self_lit = clamp(i.extra.x, 0.0, 1.0);
    c = mix(c, i.color.rgb * 1.6, self_lit) + i.color.rgb * i.extra.z;
    let dcam = distance(g.camera_pos.xyz, i.world);
    let fog = clamp((dcam - g.fog.x) / (g.fog.y - g.fog.x), 0.0, 1.0);
    shade_spec = shade_spec * (1.0 - self_lit) * (1.0 - fog * fog);
    return fogged(c, dcam);
}

@fragment
fn fs_main(i: VOut) -> @location(0) vec4<f32> {
    let dx = dpdx(i.tex_pos);
    let dy = dpdy(i.tex_pos);
    return vec4<f32>(encode_target(shade(i, dx, dy)), distance(g.camera_pos.xyz, i.world));
}

// Glass, water and flames: premultiplied alpha, drawn after everything solid (the blend keeps the distance).
@fragment
fn fs_clear(i: VOut) -> @location(0) vec4<f32> {
    let dx = dpdx(i.tex_pos);
    let dy = dpdy(i.tex_pos);
    let a = i.color.a;
    let c = shade(i, dx, dy);
    // glossy glass and water reflect at full strength over what shows through; smoke and flames just fade
    let glossy = 1.0 - smoothstep(0.15, 0.45, i.mat.x);
    let spec = shade_spec * glossy;
    return vec4<f32>(encode_target(max(c - spec, vec3<f32>(0.0)) * a + spec), a);
}

// The reflection pass draws the world mirrored in the ground plane; what is under the plane would block the view.
@fragment
fn fs_mirror(i: VOut) -> @location(0) vec4<f32> {
    let dx = dpdx(i.tex_pos);
    let dy = dpdy(i.tex_pos);
    if (i.world.y < g.misc.y + 0.02) {
        discard;
    }
    return vec4<f32>(shade(i, dx, dy), 1.0);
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
    // the sun's disc, far brighter than anything it lights (so it blooms), and the glow around it
    c = c + g.sun_color.rgb * (smoothstep(0.99975, 0.99988, s) * 30.0 + pow(s, 420.0) * 1.2 + pow(s, 12.0) * 0.08);
    // a few soft clouds
    if (dir.y > 0.0) {
        let p = dir.xz / (dir.y + 0.15) * 3.0 + vec2<f32>(g.fog.w * 0.01, 0.0);
        let cl = smoothstep(0.55, 0.85, noise2(p) * 0.65 + noise2(p * 2.7) * 0.35);
        c = mix(c, vec3<f32>(1.0, 1.0, 1.02), cl * 0.55 * clamp(dir.y * 4.0, 0.0, 1.0));
    }
    return vec4<f32>(encode_target(c), SKY_DIST);
}

// --- grass, flowers and litter: no vertex buffers; each instance is one cell of a grid that follows the camera ---

struct GrassOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) light_clip: vec4<f32>,
    @location(4) along: f32,   // 0 at the root .. 1 at the tip; -1 for litter
};

const BLADES: u32 = 5u;       // blades per cell
const BLADE_VERTS: u32 = 15u; // five triangles: two segments of two, then the tip

fn hash_u(n: u32) -> u32 {
    var x = n * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return (x >> 22u) ^ x;
}

fn rand(n: u32) -> f32 {
    return f32(hash_u(n) >> 8u) / 16777216.0;
}

// The ground mask: rgb is the ground's colour, a says what grows there (1 grass; 64/255 and up, litter on paving
// whose height in centimetres it adds; 0 nothing).
fn ground_at(xz: vec2<f32>) -> vec4<f32> {
    let t = (xz - g.mask.xy) / g.mask.z;
    let n = i32(g.mask.w);
    let c = vec2<i32>(floor(t));
    if (c.x < 0 || c.y < 0 || c.x >= n || c.y >= n) {
        return vec4<f32>(0.0);
    }
    return textureLoad(mask_tex, c, 0);
}

fn hidden() -> GrassOut {
    var o: GrassOut;
    o.clip = vec4<f32>(0.0, 0.0, -2.0, 1.0);
    o.world = vec3<f32>(0.0);
    o.normal = vec3<f32>(0.0, 1.0, 0.0);
    o.color = vec3<f32>(0.0);
    o.light_clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    o.along = 0.0;
    return o;
}

@vertex
fn vs_grass(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> GrassOut {
    let cells = u32(g.grass.z);
    let blade = vi / BLADE_VERTS;
    let k = vi % BLADE_VERTS;
    let cell = g.wind.w;
    // the cell's index in the world, so each blade keeps its place and look as the grid follows the camera
    let wx = i32(round(g.grass.x / cell)) + i32(ii % cells);
    let wz = i32(round(g.grass.y / cell)) + i32(ii / cells);
    let seed = hash_u(u32(wx + 40000) * 92821u + u32(wz + 40000)) + blade * 7919u;
    let root = (vec2<f32>(f32(wx), f32(wz)) + vec2<f32>(rand(seed), rand(seed + 1u))) * cell;
    let ground = ground_at(root);
    let dcam = distance(root, g.camera_pos.xz);
    let fade = 1.0 - smoothstep(g.grass.w * 0.65, g.grass.w, dcam);
    // fewer blades further away
    let share = mix(1.0, 0.4, smoothstep(5.0, g.grass.w * 0.8, dcam));
    if (ground.a < 0.9 || fade <= 0.0 || f32(blade) >= f32(BLADES) * share + 0.5) {
        return hidden();
    }
    // patches of wildflowers: the first blade of some cells
    let meadow = noise2(root * 0.18 + 7.0);
    let flower = blade == 0u && meadow > 0.62 && rand(seed + 2u) < 0.25;
    // a town lawn: mown short, longer in tufts and along the edges nobody reaches
    var height = mix(0.08, 0.2, rand(seed + 3u)) * mix(0.7, 1.35, noise2(root * 0.5));
    if (flower) {
        height = mix(0.2, 0.32, rand(seed + 4u));
    }
    height = height * fade;
    let width = select(mix(0.022, 0.036, rand(seed + 5u)), 0.01, flower);
    let yaw = rand(seed + 6u) * 6.2831853;
    let across = vec2<f32>(cos(yaw), sin(yaw));
    let facing = vec2<f32>(-across.y, across.x);
    // which corner of which segment this vertex is
    let tri = k / 3u;
    let corner = k % 3u;
    let seg = tri / 2u;
    var level = seg;
    var side = -1.0;
    if ((tri & 1u) == 0u) {
        if (corner == 1u) {
            side = 1.0;
        }
        if (corner == 2u) {
            level = seg + 1u;
        }
    } else {
        side = 1.0;
        if (corner >= 1u) {
            level = seg + 1u;
        }
        if (corner == 2u) {
            side = -1.0;
        }
    }
    let r = f32(level) / 3.0;
    var wid = width * select(select(select(0.0, 0.55, level == 2u), 0.85, level == 1u), 1.0, level == 0u);
    if (flower && level >= 2u) {
        wid = select(0.0, 0.042, level == 2u);
    }
    // bending: a resting lean, the wind, and anything walking through
    let t = g.fog.w;
    let gust = sin(t * 1.6 + dot(root, g.wind.xy) * 0.35) * 0.6 + sin(t * 3.3 + root.x * 1.3 + root.y * 0.7) * 0.25;
    var bend = facing * mix(0.1, 0.45, rand(seed + 7u)) + g.wind.xy * g.wind.z * (0.55 + gust);
    var squash = 1.0;
    for (var p = 0; p < 8; p = p + 1) {
        let pu = g.pushers[p];
        if (pu.w > 0.0 && pu.y < 1.5) {
            let d = root - pu.xz;
            let dl = length(d);
            let near = 1.0 - smoothstep(pu.w * 0.35, pu.w, dl);
            if (near > 0.0) {
                bend = bend + d / max(dl, 1e-3) * near * 2.2;
                squash = min(squash, 1.0 - near * 0.55);
            }
        }
    }
    let h = height * squash;
    let lean = bend * (h * r * r);
    // a bent blade is shorter, not longer
    let y = h * r / sqrt(1.0 + dot(lean, lean) / max(h * h, 1e-4) * 0.6);
    let xz = root + across * (side * wid * 0.5) + lean;
    var o: GrassOut;
    let world = vec3<f32>(xz.x, y, xz.y);
    o.world = world;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.light_clip = g.light_view_proj * vec4<f32>(world, 1.0);
    o.normal = normalize(vec3<f32>(facing.x, 0.35 + r, facing.y) - vec3<f32>(bend.x, 0.0, bend.y) * 0.3);
    // the ground's colour, darker at the root, sun-bleached toward some tips
    var col = ground.rgb * mix(0.42, 1.12, r);
    col = mix(col, col * vec3<f32>(1.25, 1.12, 0.62), rand(seed + 8u) * 0.45 * r);
    if (flower && level >= 2u) {
        let pick = rand(seed + 9u);
        col = select(select(select(vec3<f32>(0.9, 0.9, 0.86), vec3<f32>(0.95, 0.75, 0.12), pick < 0.7), vec3<f32>(0.55, 0.3, 0.75), pick < 0.45),
            vec3<f32>(0.85, 0.2, 0.2), pick < 0.2);
    }
    o.color = col;
    o.along = r;
    return o;
}

@vertex
fn vs_litter(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> GrassOut {
    let cells = 48u;
    let cell = 1.5;
    // its own coarser grid, centred on the camera
    let wx = i32(floor(g.camera_pos.x / cell)) - i32(cells / 2u) + i32(ii % cells);
    let wz = i32(floor(g.camera_pos.z / cell)) - i32(cells / 2u) + i32(ii / cells);
    let seed = hash_u(u32(wx + 40000) * 6007u + u32(wz + 40000) + 17u);
    let at = (vec2<f32>(f32(wx), f32(wz)) + vec2<f32>(rand(seed), rand(seed + 1u))) * cell;
    let ground = ground_at(at);
    let code = ground.a * 255.0;
    // more litter in some spots than in others
    let density = 0.05 + 0.25 * smoothstep(0.55, 0.85, noise2(at * 0.07 + 3.0));
    if (code < 63.5 || code > 191.5 || rand(seed + 2u) > density || distance(at, g.camera_pos.xz) > 34.0) {
        return hidden();
    }
    let top = (code - 64.0) * 0.01;
    let size = mix(0.07, 0.2, rand(seed + 3u));
    let yaw = rand(seed + 4u) * 6.2831853;
    let ax = vec2<f32>(cos(yaw), sin(yaw)) * size;
    let az = vec2<f32>(-ax.y, ax.x) * mix(0.5, 1.0, rand(seed + 5u));
    // two triangles of a quad lying flat
    var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[vi % 6u];
    let xz = at + ax * c.x * 0.5 + az * c.y * 0.5;
    let world = vec3<f32>(xz.x, top + 0.006 + rand(seed + 6u) * 0.004 * (c.x + 1.0), xz.y);
    var o: GrassOut;
    o.world = world;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.light_clip = g.light_view_proj * vec4<f32>(world, 1.0);
    o.normal = vec3<f32>(0.0, 1.0, 0.0);
    let pick = rand(seed + 7u);
    // paper, newsprint, cardboard, a red can, a blue wrapper
    o.color = select(select(select(select(vec3<f32>(0.82, 0.8, 0.74), vec3<f32>(0.5, 0.5, 0.48), pick < 0.75), vec3<f32>(0.42, 0.3, 0.18), pick < 0.55),
        vec3<f32>(0.6, 0.08, 0.06), pick < 0.3), vec3<f32>(0.12, 0.25, 0.55), pick < 0.15);
    o.along = -1.0;
    return o;
}

@fragment
fn fs_grass(i: GrassOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let l = normalize(g.sun_dir.xyz);
    let v = normalize(g.camera_pos.xyz - i.world);
    let sun = sun_tap(i.light_clip, 0.002);
    var c: vec3<f32>;
    if (i.along < 0.0) {
        let amb = mix(g.ground.rgb, g.sky_top.rgb, 0.85) * 0.62 * 0.8;
        c = i.color * (amb + g.sun_color.rgb * max(l.y, 0.0) * sun);
    } else {
        var n = normalize(i.normal);
        if (!front) {
            n = -n;
        }
        // blades are lit mostly like the ground they grow from, and glow when the sun is behind them
        let ns = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), 0.55));
        let through = pow(max(dot(-v, l), 0.0), 3.0) * 0.6 * i.along;
        let amb = mix(g.ground.rgb, g.sky_top.rgb, 0.7) * 0.62 * mix(0.45, 1.0, i.along);
        c = i.color * (amb + g.sun_color.rgb * (max(dot(ns, l), 0.0) + through) * sun);
    }
    let dcam = distance(g.camera_pos.xyz, i.world);
    return vec4<f32>(encode_target(fogged(c, dcam)), dcam);
}
