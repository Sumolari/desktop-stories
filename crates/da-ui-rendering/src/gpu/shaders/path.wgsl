// The fills and strokes of shapes, and the stencil writes of path clips.
// The paint is in group 1 (a uniform with a dynamic offset), its picture in group 2.
// Colors in the uniform are straight alpha; the output is premultiplied alpha.
// `KIND` and `MAX_STOPS` come before this source: each kind of paint has its own pipeline, so
// that the shader of a kind has only its own code. One shader for all kinds took 170 ms for the
// journal on the Apple TV HD (A8), against 0.2 ms for a shader with one color.

const SOLID: u32 = 0u;
const LINEAR: u32 = 1u;
const RADIAL: u32 = 2u;
const PICTURE: u32 = 3u;

struct PathPaint {
    // kind, stop count, unused, unused
    header: vec4<u32>,
    // linear: start.xy, end.xy; radial: center.xy, radius, unused
    geometry: vec4<f32>,
    // opacity of a picture, unused
    extra: vec4<f32>,
    offsets: array<vec4<f32>, 2>,
    colors: array<vec4<f32>, 8>,
}

@group(1) @binding(0) var<uniform> paint: PathPaint;
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(2) @binding(1) var picture_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
}

@vertex
fn vs(@location(0) device: vec2<f32>, @location(1) local: vec2<f32>) -> VertexOut {
    var out: VertexOut;
    out.position = to_clip(device);
    out.local = local;
    return out;
}

fn stop_offset(index: u32) -> f32 {
    return paint.offsets[index / 4u][index % 4u];
}

fn premultiply(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(color.rgb * color.a, color.a);
}

// The color at `t` with pad spread: the first color before the first stop, the last after.
// Each stop mixes toward its color by the part of its span before `t`. The loop has a
// fixed count, so the compiler can unroll it and read the stops at fixed places. A gradient
// of two colors has a pipeline with no more stops: with the loop of eight, that of a row of
// 1100 x 170 px took 2.5 ms on the Apple TV HD.
fn gradient(t: f32) -> vec4<f32> {
    let count = min(paint.header.y, MAX_STOPS);
    var color = paint.colors[0];
    for (var index = 1u; index < MAX_STOPS; index = index + 1u) {
        if index < count {
            let low = stop_offset(index - 1u);
            let to = stop_offset(index);
            let span = to - low;
            var amount = select(0.0, 1.0, t > to);
            if span > 0.0 {
                amount = clamp((t - low) / span, 0.0, 1.0);
            }
            color = mix(color, paint.colors[index], amount);
        }
    }
    return color;
}

// The texel under `local` (scene pixels from the scene origin) of the picture repeated from
// the scene origin, as `FilterQuality::Nearest`. The middle of the pixel keeps the division
// away from the edges of the tile, where a GPU division can round to the next tile.
fn texel(local: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let at = min(floor(fract((floor(local) + 0.5) / size) * size), size - 1.0);
    return textureLoad(picture, vec2<i32>(at), 0);
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    if KIND == LINEAR {
        let start = paint.geometry.xy;
        let along = paint.geometry.zw - start;
        let length_squared = dot(along, along);
        var t = 0.0;
        if length_squared > 0.0 {
            t = dot(in.local - start, along) / length_squared;
        }
        return premultiply(gradient(t));
    }
    if KIND == RADIAL {
        var t = 0.0;
        if paint.geometry.z > 0.0 {
            t = distance(in.local, paint.geometry.xy) / paint.geometry.z;
        }
        return premultiply(gradient(t));
    }
    if KIND == PICTURE {
        return texel(in.local) * paint.extra.x;
    }
    return premultiply(paint.colors[0]);
}

