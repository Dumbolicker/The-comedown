// Full-screen pass: scales the 3D frame up to the output, adds the light shafts and the bloom, grades the picture
// through the look's lookup table (exposure, white balance, contrast, saturation, a filmic tone curve: see grade.rs),
// and applies the game's screen effects (hue shift, wobble, glitch bars, grey comedown, tint, vignette, flash).
// Then the UI layer goes on top.

struct Post {
    out: vec4<f32>,    // x: 1 when the output needs manual sRGB encoding, yz: output size in pixels, w: 1 for an 8-bit scene
    a: vec4<f32>,      // x: saturation (times the look's), y: extra S-curve, z: vignette, w: time
    tint: vec4<f32>,   // rgb tint, a: amount
    flash: vec4<f32>,  // rgb flash colour, a: amount
    fx: vec4<f32>,     // x: hue shift (radians), y: wobble, z: glitch, w: grey
    comp: vec4<f32>,   // x: bloom strength (0 off), y: 1 with light shafts, z: exposure multiplier
    lut: vec4<f32>,    // x: the table's lowest stop around mid grey, y: stops it covers, z: entries per side
};

@group(0) @binding(0) var<uniform> p: Post;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var lin: sampler;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;
@group(0) @binding(4) var vol_tex: texture_2d<f32>;
@group(0) @binding(5) var lut_tex: texture_3d<f32>;

struct FsIn {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FsIn {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var o: FsIn;
    o.clip = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return o;
}

fn hash1(x: f32) -> f32 {
    return fract(sin(x * 91.3458) * 47453.5453);
}

fn scene_at(uv: vec2<f32>) -> vec3<f32> {
    let c = max(textureSampleLevel(scene, lin, uv, 0.0).rgb, vec3<f32>(0.0));
    // the 8-bit fallback stored x / (1 + x)
    let y = min(c, vec3<f32>(0.999));
    return select(c, y / (1.0 - y), p.out.w > 0.5);
}

// Light shafts: the quarter-resolution result, upsampled with weights that favour samples at the same depth (so
// shafts don't bleed across the edges of near objects).
fn shafts(uv: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    let sd = vec2<i32>(textureDimensions(scene));
    let d = textureLoad(scene, clamp(vec2<i32>(uv * vec2<f32>(sd)), vec2<i32>(0), sd - vec2<i32>(1)), 0).a;
    let vd = vec2<i32>(textureDimensions(vol_tex));
    let q = uv * vec2<f32>(vd) - 0.5;
    let b = floor(q);
    let f = q - b;
    var acc = vec4<f32>(0.0);
    var ws = 0.0;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let o = vec2<f32>(f32(k & 1u), f32(k >> 1u));
        let cc = clamp(vec2<i32>(b + o), vec2<i32>(0), vd - vec2<i32>(1));
        let v = textureLoad(vol_tex, cc, 0);
        let dk = textureLoad(scene, clamp(cc * 4 + vec2<i32>(2), vec2<i32>(0), sd - vec2<i32>(1)), 0).a;
        let bw = select(1.0 - f.x, f.x, o.x > 0.5) * select(1.0 - f.y, f.y, o.y > 0.5);
        let w = (bw + 1e-3) / (0.02 + abs(dk - d) / max(d, 0.5));
        acc = acc + v * w;
        ws = ws + w;
    }
    let v = acc / max(ws, 1e-5);
    return c * v.a + v.rgb;
}

// The look: linear light in, display colour (sRGB-encoded) out, through the 3D table built by grade.rs.
fn grade(c: vec3<f32>) -> vec3<f32> {
    let u = clamp((log2(max(c, vec3<f32>(1e-7)) / 0.18) - p.lut.x) / p.lut.y, vec3<f32>(0.0), vec3<f32>(1.0));
    let n = p.lut.z;
    return textureSampleLevel(lut_tex, lin, (u * (n - 1.0) + 0.5) / n, 0.0).rgb;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_post(i: FsIn) -> @location(0) vec4<f32> {
    let t = p.a.w;
    var uv = i.uv;
    // wobble: a slow sideways wave (drunk sway, the kaleidoscope)
    uv.x = uv.x + sin(uv.y * 9.0 + t * 2.1) * 0.006 * p.fx.y;
    uv.y = uv.y + cos(uv.x * 7.0 + t * 1.7) * 0.004 * p.fx.y;
    // glitch: horizontal bars jump sideways
    if (p.fx.z > 0.0) {
        let band = floor(uv.y * 24.0);
        let k = hash1(band + floor(t * 12.0));
        if (k < 0.18 * p.fx.z) {
            uv.x = uv.x + (hash1(band * 3.1 + t) - 0.5) * 0.08 * p.fx.z;
        }
    }
    var c = scene_at(uv);
    if (p.fx.z > 0.0) {
        // colour split on glitchy frames
        c = vec3<f32>(scene_at(uv + vec2<f32>(0.004 * p.fx.z, 0.0)).r, c.g, c.b);
    }
    if (p.comp.y > 0.5) {
        c = shafts(uv, c);
    }
    if (p.comp.x > 0.0) {
        c = c + textureSampleLevel(bloom_tex, lin, uv, 0.0).rgb * p.comp.x;
    }
    c = c * p.comp.z;
    // hue rotation in YIQ
    if (abs(p.fx.x) > 0.0001) {
        let yiq = mat3x3<f32>(vec3<f32>(0.299, 0.596, 0.211), vec3<f32>(0.587, -0.274, -0.523), vec3<f32>(0.114, -0.322, 0.312)) * c;
        let ca = cos(p.fx.x);
        let sa = sin(p.fx.x);
        let r = vec3<f32>(yiq.x, yiq.y * ca - yiq.z * sa, yiq.y * sa + yiq.z * ca);
        c = max(mat3x3<f32>(vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.956, -0.272, -1.106), vec3<f32>(0.621, -0.647, 1.703)) * r, vec3<f32>(0.0));
    }
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = max(mix(vec3<f32>(luma), c, p.a.x), vec3<f32>(0.0));
    c = mix(c, vec3<f32>(luma * 0.9), p.fx.w);
    var d = grade(c);
    // the effects' extra punch, tint, vignette and flash, in display space
    d = mix(d, d * d * (3.0 - 2.0 * d), p.a.y);
    d = mix(d, d * p.tint.rgb, p.tint.a);
    let v = distance(i.uv, vec2<f32>(0.5));
    d = d * (1.0 - p.a.z * smoothstep(0.35, 0.85, v));
    d = mix(d, p.flash.rgb, p.flash.a);
    // a little noise hides banding in smooth gradients (the sky)
    d = d + (fract(52.9829189 * fract(dot(i.clip.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    d = clamp(d, vec3<f32>(0.0), vec3<f32>(1.0));
    // back to linear for an sRGB output, or stay encoded for a plain one
    return vec4<f32>(select(srgb_to_linear(d), d, p.out.x > 0.5), 1.0);
}
