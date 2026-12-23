// One pass of the blur of a backdrop: a triangle that covers the target, and for each
// pixel the weighted sum of the source at `blur.step` times each tap offset, on both sides.
// The sampler is bilinear and repeats the edge pixels outside the source: a tap between
// two texels reads both (the weights and offsets come from `BlurDraw`).

struct Blur {
    // One texel of the source in UV units, along the blur direction.
    step: vec2<f32>,
    // The count of taps on each side.
    taps: f32,
    // The weight of the middle texel.
    middle: f32,
    // The premultiplied color over the result (0 before the last pass).
    tint: vec4<f32>,
    // The taps: offset in texels and weight, two in each vector.
    pairs: array<vec4<f32>, 16>,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var source_sampler: sampler;
@group(2) @binding(0) var<uniform> blur: Blur;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> VertexOut {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VertexOut;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    var sum = blur.middle * textureSampleLevel(source, source_sampler, in.uv, 0.0);
    let taps = u32(blur.taps);
    for (var k = 0u; k < taps; k++) {
        let pair = blur.pairs[k / 2u];
        let tap = select(pair.zw, pair.xy, k % 2u == 0u);
        let offset = blur.step * tap.x;
        sum += tap.y * (textureSampleLevel(source, source_sampler, in.uv + offset, 0.0)
            + textureSampleLevel(source, source_sampler, in.uv - offset, 0.0));
    }
    return blur.tint + sum * (1.0 - blur.tint.a);
}
