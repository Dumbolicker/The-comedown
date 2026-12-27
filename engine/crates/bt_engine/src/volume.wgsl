// Light shafts (volumetric light), at a quarter of the scene's resolution. Marches each view ray through a thin
// height fog, asks the sun's shadow map at every step whether the sun reaches that point, and adds the light the haze
// scatters toward the camera: the sun's (strongest looking toward it), the sky's, and the point lights'. Writes the
// scattered light and how much of the scene behind still shows through; the post pass combines them.

@group(1) @binding(0) var scene_tex: texture_2d<f32>;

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

// Henyey-Greenstein phase function: how much light scatters by an angle (g > 0 favours forward).
fn hg(cos_t: f32, k: f32) -> f32 {
    let k2 = k * k;
    return (1.0 - k2) / (4.0 * PI * pow(max(1.0 + k2 - 2.0 * k * cos_t, 1e-4), 1.5));
}

@fragment
fn fs_volume(i: FullOut) -> @location(0) vec4<f32> {
    let full = vec2<i32>(textureDimensions(scene_tex));
    let px = clamp(vec2<i32>(i.clip.xy) * 4 + vec2<i32>(2), vec2<i32>(0), full - vec2<i32>(1));
    let d = textureLoad(scene_tex, px, 0).a;
    let ndc = vec2<f32>(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0);
    let far = g.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - g.camera_pos.xyz);
    let steps = clamp(i32(g.vol.x), 1, 32);
    // steps bunch up near the camera, where the shadows of nearby trees and buildings make the shafts
    let range = min(d, g.vol.y);
    let fs = f32(steps);
    // interleaved gradient noise (Jimenez 2014) staggers neighbouring pixels' samples
    let jitter = fract(52.9829189 * fract(dot(i.clip.xy, vec2<f32>(0.06711056, 0.00583715))));
    let l = normalize(g.sun_dir.xyz);
    let cos_t = dot(dir, l);
    // a forward lobe (light streaming toward you past whatever blocks the sun) and a faint backward one
    let sun = g.sun_color.rgb * PI * mix(hg(cos_t, -0.15), hg(cos_t, 0.72), 0.75);
    let sky = mix(g.ground.rgb, mix(g.sky_horizon.rgb, g.sky_top.rgb, 0.4), 0.65) * 0.25;
    let count = i32(g.info.x);
    var trans = 1.0;
    var scat = vec3<f32>(0.0);
    for (var k = 0; k < 32; k = k + 1) {
        if (k >= steps) {
            break;
        }
        let u0 = (f32(k) + jitter) / fs;
        let t = range * u0 * u0;
        let dt = range * (2.0 * u0 + 1.0 / fs) / fs;
        let p = g.camera_pos.xyz + dir * t;
        let drift = vec2<f32>(g.fog.w * 0.03, g.fog.w * 0.012);
        let n = noise2(p.xz * 0.045 + drift) * 0.6 + noise2(p.xz * 0.13 - vec2<f32>(p.y * 0.08)) * 0.4;
        let sigma = g.vol.z * exp(-max(p.y, 0.0) / g.vol.w) * (0.55 + 0.9 * n);
        let vis = sun_tap(g.light_view_proj * vec4<f32>(p, 1.0), 0.002);
        var glow = vec3<f32>(0.0);
        for (var j = 0; j < 8; j = j + 1) {
            if (j >= count) {
                break;
            }
            let lp = g.light_pos[j];
            let fall = clamp(1.0 - distance(lp.xyz, p) / lp.w, 0.0, 1.0);
            glow = glow + g.light_color[j].rgb * (fall * fall * fall);
        }
        let ext = exp(-sigma * dt);
        // each step adds what it scatters (scattering albedo 1), dimmed by the haze in front of it; lamps and fires
        // get a denser local haze so their halos read
        // (a soft cap keeps an explosion's flash from turning the whole haze white)
        let halo = glow * (sigma * 5.0 * dt);
        scat = scat + trans * ((sun * vis + sky) * (1.0 - ext) + halo / (1.0 + halo));
        trans = trans * ext;
    }
    return vec4<f32>(scat, trans);
}
