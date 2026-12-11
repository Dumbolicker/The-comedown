// Full-screen pass: scales the 3D frame up to the output, grades it (saturation, S-curve, vignette) and applies the
// game's screen effects (hue shift, wobble, glitch bars, grey comedown, tint, flash). Then the UI layer on top.

struct Post {
    a: vec4<f32>,      // x: saturation, y: contrast (S-curve amount), z: vignette, w: time
    tint: vec4<f32>,   // rgb tint, a: amount
    flash: vec4<f32>,  // rgb flash colour, a: amount
    fx: vec4<f32>,     // x: hue shift (radians), y: wobble, z: glitch, w: grey
    out: vec4<f32>,    // x: 1 when the output needs manual sRGB encoding, yz: output size in pixels
};

@group(0) @binding(0) var<uniform> p: Post;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var scene_sampler: sampler;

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

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn hash1(x: f32) -> f32 {
    return fract(sin(x * 91.3458) * 47453.5453);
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
    var c = textureSampleLevel(scene, scene_sampler, uv, 0.0).rgb;
    if (p.fx.z > 0.0) {
        // colour split on glitchy frames
        let r = textureSampleLevel(scene, scene_sampler, uv + vec2<f32>(0.004 * p.fx.z, 0.0), 0.0).r;
        c = vec3<f32>(r, c.g, c.b);
    }
    // hue rotation in YIQ
    if (abs(p.fx.x) > 0.0001) {
        let yiq = mat3x3<f32>(vec3<f32>(0.299, 0.596, 0.211), vec3<f32>(0.587, -0.274, -0.523), vec3<f32>(0.114, -0.322, 0.312)) * c;
        let ca = cos(p.fx.x);
        let sa = sin(p.fx.x);
        let r = vec3<f32>(yiq.x, yiq.y * ca - yiq.z * sa, yiq.y * sa + yiq.z * ca);
        c = max(mat3x3<f32>(vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.956, -0.272, -1.106), vec3<f32>(0.621, -0.647, 1.703)) * r, vec3<f32>(0.0));
    }
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(luma), c, p.a.x);
    c = mix(c, vec3<f32>(luma * 0.9), p.fx.w);
    // gentle S-curve, applied in display space
    var d = to_srgb(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)));
    d = mix(d, d * d * (3.0 - 2.0 * d), p.a.y);
    d = mix(d, d * p.tint.rgb, p.tint.a);
    let v = distance(i.uv, vec2<f32>(0.5));
    d = d * (1.0 - p.a.z * smoothstep(0.35, 0.85, v));
    d = mix(d, p.flash.rgb, p.flash.a);
    // back to linear for an sRGB output, or stay encoded for a plain one
    let lin = pow(max(d, vec3<f32>(0.0)), vec3<f32>(2.2));
    return vec4<f32>(select(lin, d, p.out.x > 0.5), 1.0);
}
