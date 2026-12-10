// Text of the GPU back end: glyph quads from the glyph atlas and solid band quads.
// `GpuContext::shader` puts the viewport (group 0, `to_clip`) in front of this source.
// The output is premultiplied, as the CPU blend.

// RGBA with straight alpha. Alpha glyphs keep their coverage in `a`. The sampler of the
// shared texture layout is not used: `textureLoad` reads one texel per pixel.
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

const MODE_ALPHA: u32 = 0u;
const MODE_COLOR: u32 = 1u;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) mode: u32,
}

@vertex
fn vs(
    @location(0) position: vec2<f32>,
    @location(1) texel: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) mode: u32,
) -> VertexOut {
    var out: VertexOut;
    out.position = to_clip(position);
    out.texel = texel;
    out.color = color;
    out.mode = mode;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    var rgb = in.color.rgb;
    var alpha = in.color.a;
    if in.mode == MODE_ALPHA || in.mode == MODE_COLOR {
        let texel = textureLoad(atlas, vec2<i32>(floor(in.texel)), 0);
        alpha = alpha * texel.a;
        if in.mode == MODE_COLOR {
            rgb = texel.rgb;
        }
    }
    return vec4<f32>(rgb * alpha, alpha);
}
