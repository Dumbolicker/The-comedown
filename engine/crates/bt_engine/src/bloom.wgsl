// Bloom: light brighter than white (glowing signs, flames, the sun, hot highlights) spills softly onto its
// surroundings. The bright part of the scene is halved again and again with a 13-tap filter (Jimenez, "Next
// Generation Post Processing in Call of Duty: Advanced Warfare", SIGGRAPH 2014), the first halving weighting each
// 2x2 block by 1 / (1 + brightness) so lone bright pixels don't flicker (Karis); then each level is blurred with a
// 3x3 tent and added onto the next larger one.

struct Bloom {
    texel: vec4<f32>,   // xy: the source's texel size, z: threshold, w: soft knee (fraction of the threshold)
    mode: vec4<f32>,    // x: 1 on the first halving (threshold and flicker guard)
};

@group(0) @binding(0) var<uniform> b: Bloom;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var src_sampler: sampler;

struct FullOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var o: FullOut;
    o.clip = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return o;
}

fn tap(uv: vec2<f32>, o: vec2<f32>) -> vec3<f32> {
    return max(textureSampleLevel(src, src_sampler, uv + o * b.texel.xy, 0.0).rgb, vec3<f32>(0.0));
}

fn karis(c: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + max(c.r, max(c.g, c.b)));
}

// Keeps only light above the threshold, with a soft knee so the cut doesn't show.
fn bright(c: vec3<f32>) -> vec3<f32> {
    let br = max(c.r, max(c.g, c.b));
    let knee = b.texel.z * b.texel.w + 1e-4;
    var soft = clamp(br - b.texel.z + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee);
    return c * (max(soft, br - b.texel.z) / max(br, 1e-4));
}

@fragment
fn fs_down(i: FullOut) -> @location(0) vec4<f32> {
    let uv = i.uv;
    let a = tap(uv, vec2<f32>(-2.0, -2.0));
    let bb = tap(uv, vec2<f32>(0.0, -2.0));
    let c = tap(uv, vec2<f32>(2.0, -2.0));
    let d = tap(uv, vec2<f32>(-2.0, 0.0));
    let e = tap(uv, vec2<f32>(0.0, 0.0));
    let f = tap(uv, vec2<f32>(2.0, 0.0));
    let gg = tap(uv, vec2<f32>(-2.0, 2.0));
    let h = tap(uv, vec2<f32>(0.0, 2.0));
    let ii = tap(uv, vec2<f32>(2.0, 2.0));
    let j = tap(uv, vec2<f32>(-1.0, -1.0));
    let k = tap(uv, vec2<f32>(1.0, -1.0));
    let l = tap(uv, vec2<f32>(-1.0, 1.0));
    let m = tap(uv, vec2<f32>(1.0, 1.0));
    if (b.mode.x > 0.5) {
        let b0 = (j + k + l + m) * 0.25;
        let b1 = (a + bb + d + e) * 0.25;
        let b2 = (bb + c + e + f) * 0.25;
        let b3 = (d + e + gg + h) * 0.25;
        let b4 = (e + f + h + ii) * 0.25;
        let w0 = karis(b0) * 0.5;
        let w1 = karis(b1) * 0.125;
        let w2 = karis(b2) * 0.125;
        let w3 = karis(b3) * 0.125;
        let w4 = karis(b4) * 0.125;
        let avg = (b0 * w0 + b1 * w1 + b2 * w2 + b3 * w3 + b4 * w4) / (w0 + w1 + w2 + w3 + w4);
        return vec4<f32>(bright(avg), 1.0);
    }
    let o = e * 0.125 + (a + c + gg + ii) * 0.03125 + (bb + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
    return vec4<f32>(o, 1.0);
}

@fragment
fn fs_up(i: FullOut) -> @location(0) vec4<f32> {
    let uv = i.uv;
    var c = tap(uv, vec2<f32>(0.0, 0.0)) * 4.0;
    c = c + (tap(uv, vec2<f32>(-1.0, 0.0)) + tap(uv, vec2<f32>(1.0, 0.0)) + tap(uv, vec2<f32>(0.0, -1.0)) + tap(uv, vec2<f32>(0.0, 1.0))) * 2.0;
    c = c + tap(uv, vec2<f32>(-1.0, -1.0)) + tap(uv, vec2<f32>(1.0, -1.0)) + tap(uv, vec2<f32>(-1.0, 1.0)) + tap(uv, vec2<f32>(1.0, 1.0));
    return vec4<f32>(c / 16.0, 1.0);
}
