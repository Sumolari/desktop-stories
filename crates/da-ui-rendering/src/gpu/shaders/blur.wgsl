// One direction of a Gaussian blur (the backdrop of a dialog): a triangle that covers the
// target, and for each pixel the weighted mean of the source along `blur.step`. The
// sampler repeats the edge pixels outside the source.

struct Blur {
    // One output pixel in source UV units, along the blur direction.
    step: vec2<f32>,
    // The standard deviation and the count of samples on each side, in output pixels.
    sigma: f32,
    radius: f32,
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
    var sum = textureSampleLevel(source, source_sampler, in.uv, 0.0);
    var total = 1.0;
    let radius = i32(blur.radius);
    let spread = 2.0 * blur.sigma * blur.sigma;
    for (var k = 1; k <= radius; k++) {
        let distance = f32(k);
        let weight = exp(-distance * distance / spread);
        let offset = blur.step * distance;
        sum += weight * (textureSampleLevel(source, source_sampler, in.uv + offset, 0.0)
            + textureSampleLevel(source, source_sampler, in.uv - offset, 0.0));
        total += 2.0 * weight;
    }
    return sum / total;
}
