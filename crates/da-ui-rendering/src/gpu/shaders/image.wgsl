// Textured quads. The texture holds premultiplied alpha; `color` is a premultiplied multiplier
// (the opacity of an image, or the color of a fill rect on a white texel).
// `edge` is the size of a rotated image in its own pixels (0 for other quads). The quad of a
// rotated image is one pixel larger on each side; the shader multiplies by the part of the
// pixel inside the image (4 × 4 samples), as the anti-aliasing of the CPU back end. The sampler clamps to the
// edge, as `SpreadMode::Pad` on the CPU.

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) edge: vec2<f32>,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) edge: vec2<f32>,
}

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

@vertex
fn vs(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.position = to_clip(in.position);
    out.uv = in.uv;
    out.color = in.color;
    out.edge = in.edge;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(picture, picture_sampler, in.uv) * in.color;
    let local = in.uv * in.edge;
    let step_x = dpdx(local);
    let step_y = dpdy(local);
    if in.edge.x <= 0.0 {
        return texel;
    }
    // 4 × 4 samples in the pixel, as the supersampling of the `tiny-skia` anti-aliasing.
    var inside = 0.0;
    for (var i = 0; i < 4; i++) {
        for (var j = 0; j < 4; j++) {
            let offset = (vec2<f32>(f32(i), f32(j)) + vec2<f32>(0.5)) / 4.0 - vec2<f32>(0.5);
            let p = local + step_x * offset.x + step_y * offset.y;
            if all(p >= vec2<f32>(0.0)) && all(p < in.edge) {
                inside += 1.0;
            }
        }
    }
    return texel * (inside / 16.0);
}
