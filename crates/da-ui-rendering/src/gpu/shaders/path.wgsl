// The fills and strokes of shapes, and the stencil writes of path clips.
// The paint is in group 1 (a uniform with a dynamic offset), its picture in group 2.
// Colors in the uniform are straight alpha; the output is premultiplied alpha.

const MAX_STOPS: u32 = 8u;
const SOLID: u32 = 0u;
const LINEAR: u32 = 1u;
const RADIAL: u32 = 2u;
const LINES: u32 = 3u;
const NOISE: u32 = 4u;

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
fn gradient(t: f32) -> vec4<f32> {
    let count = min(paint.header.y, MAX_STOPS);
    if t <= stop_offset(0u) {
        return paint.colors[0];
    }
    for (var index = 1u; index < count; index = index + 1u) {
        let to = stop_offset(index);
        if t <= to {
            let low = stop_offset(index - 1u);
            let span = to - low;
            var amount = 0.0;
            if span > 0.0 {
                amount = (t - low) / span;
            }
            return mix(paint.colors[index - 1u], paint.colors[index], amount);
        }
    }
    return paint.colors[count - 1u];
}

// The texel under `local` (scene pixels from the scene origin), as `FilterQuality::Nearest`.
fn texel(local: vec2<f32>, repeat: bool) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    var at = vec2<i32>(floor(local));
    if repeat {
        at = ((at % size) + size) % size;
    } else {
        at = clamp(at, vec2<i32>(0, 0), size - vec2<i32>(1, 1));
    }
    return textureLoad(picture, at, 0);
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    let kind = paint.header.x;
    if kind == LINEAR {
        let start = paint.geometry.xy;
        let along = paint.geometry.zw - start;
        let length_squared = dot(along, along);
        var t = 0.0;
        if length_squared > 0.0 {
            t = dot(in.local - start, along) / length_squared;
        }
        return premultiply(gradient(t));
    }
    if kind == RADIAL {
        var t = 0.0;
        if paint.geometry.z > 0.0 {
            t = distance(in.local, paint.geometry.xy) / paint.geometry.z;
        }
        return premultiply(gradient(t));
    }
    if kind == LINES {
        return texel(in.local, true);
    }
    if kind == NOISE {
        return texel(in.local, false) * paint.extra.x;
    }
    return premultiply(paint.colors[0]);
}

