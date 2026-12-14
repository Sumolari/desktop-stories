// The ring picture as palette indexes: the steps of `da_render::ring_tiles` in their order,
// one instance each. Red is the palette index / 255, green is 1 for a pixel that shows
// something. A fill (kind 0) writes its index; a tile reads the tile atlas (palette indexes
// / 255 in red), and a transparent tile (kind 2) does not write index 0.

struct Step {
    // Left, top, right and bottom of the drawn part, in ring pixels.
    @location(0) rect: vec4<f32>,
    // The atlas pixel at the left top corner of `rect`.
    @location(1) atlas: vec2<f32>,
    // The kind (0 fill, 1 tile, 2 transparent tile) and the index of a fill.
    @location(2) kind_index: vec2<f32>,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) atlas: vec2<f32>,
    @location(1) kind_index: vec2<f32>,
}

@group(1) @binding(0) var atlas: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) corner: u32, step: Step) -> VertexOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let position = mix(step.rect.xy, step.rect.zw, corners[corner]);
    var out: VertexOut;
    out.position = to_clip(position);
    out.atlas = step.atlas + position - step.rect.xy;
    out.kind_index = step.kind_index;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    var index = round(in.kind_index.y);
    if in.kind_index.x > 0.5 {
        index = round(textureLoad(atlas, vec2<i32>(floor(in.atlas)), 0).r * 255.0);
        if in.kind_index.x > 1.5 && index == 0.0 {
            discard;
        }
    }
    return vec4<f32>(index / 255.0, 1.0, 0.0, 1.0);
}
