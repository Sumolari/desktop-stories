// Composites a layer texture (premultiplied alpha) with its opacity and the CSS `sepia()`
// matrix of the Filter Effects specification (as `src/cpu/effects.rs`). The matrix has no
// offset, so it applies to premultiplied values; each channel is clamped to 0..=alpha.

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    // x: opacity, y: sepia amount (0: no filter).
    @location(2) effect: vec2<f32>,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) effect: vec2<f32>,
}

@group(1) @binding(0) var layer: texture_2d<f32>;
@group(1) @binding(1) var layer_sampler: sampler;

@vertex
fn vs(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.position = to_clip(in.position);
    out.uv = in.uv;
    out.effect = in.effect;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    var color = textureSample(layer, layer_sampler, in.uv);
    let rest = 1.0 - clamp(in.effect.y, 0.0, 1.0);
    if in.effect.y > 0.0 {
        // WGSL matrices are column-major: each vec3 here is one column.
        let sepia = mat3x3<f32>(
            vec3<f32>(0.393 + 0.607 * rest, 0.349 - 0.349 * rest, 0.272 - 0.272 * rest),
            vec3<f32>(0.769 - 0.769 * rest, 0.686 + 0.314 * rest, 0.534 - 0.534 * rest),
            vec3<f32>(0.189 - 0.189 * rest, 0.168 - 0.168 * rest, 0.131 + 0.869 * rest),
        );
        // The CPU back end rounds to 8 bits after the matrix.
        let rgb = round(clamp(sepia * color.rgb, vec3<f32>(0.0), vec3<f32>(color.a)) * 255.0) / 255.0;
        color = vec4<f32>(rgb, color.a);
    }
    return color * in.effect.x;
}
