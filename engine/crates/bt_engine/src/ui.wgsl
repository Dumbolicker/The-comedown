// The UI layer: pixel-space quads, colour from sRGB bytes, coverage from the font atlas (a white texel for solid
// fills), premultiplied alpha over the finished frame.

struct Post {
    a: vec4<f32>,
    tint: vec4<f32>,
    flash: vec4<f32>,
    fx: vec4<f32>,
    out: vec4<f32>,    // x: 1 when the output needs manual sRGB encoding, yz: output size in pixels
};

@group(0) @binding(0) var<uniform> p: Post;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;


struct UiIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct UiOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_ui(v: UiIn) -> UiOut {
    var o: UiOut;
    let size = p.out.yz;
    o.clip = vec4<f32>(v.pos.x / size.x * 2.0 - 1.0, 1.0 - v.pos.y / size.y * 2.0, 0.0, 1.0);
    o.uv = v.uv;
    o.color = v.color;
    return o;
}

@fragment
fn fs_ui(i: UiOut) -> @location(0) vec4<f32> {
    let cover = textureSampleLevel(atlas, atlas_sampler, i.uv, 0.0).r;
    let a = i.color.a * cover;
    let rgb = select(pow(i.color.rgb, vec3<f32>(2.2)), i.color.rgb, p.out.x > 0.5);
    return vec4<f32>(rgb * a, a);
}
