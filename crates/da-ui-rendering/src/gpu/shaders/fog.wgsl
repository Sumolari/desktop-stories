// The blocks of the play area (one pixel for each game pixel), as `FogRenderer::blocks` of
// `fog.rs` makes them on the CPU, with the same steps: the fog over the ring, then the black
// bars of the closed sides, then the clear view. The target has the size of the block grid.
// The ring picture has straight alpha; the result has premultiplied alpha.

struct Fog {
    // The block of the ring origin (x, y) and of the view (x, y).
    origin_view: vec4<i32>,
    // The view size in blocks, the plan (0 fog, 1 opaque, 2 empty), the count of closed
    // bars and the side of the ring picture.
    plan: vec4<i32>,
    // The rectangle with fog: x, y, width, height in blocks.
    fog_rect: vec4<i32>,
    closed: array<vec4<i32>, 4>,
    parchment: vec4<f32>,
    // The rows of the grayscale and the sepia matrices.
    gray: array<vec4<f32>, 3>,
    sepia: array<vec4<f32>, 3>,
    // Contrast, brightness, the opacity of the sepia content, the opacity of the lower tile
    // of a corner.
    look: vec4<f32>,
    // The tile size of the ring picture.
    tile: vec4<i32>,
}

@group(1) @binding(0) var ring: texture_2d<f32>;
@group(1) @binding(1) var masks: texture_2d<f32>;
@group(1) @binding(2) var<uniform> fog: Fog;

// One triangle that covers the target.
@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn inside(p: vec2<i32>, r: vec4<i32>) -> bool {
    return p.x >= r.x && p.y >= r.y && p.x < r.x + r.z && p.y < r.y + r.w;
}

fn in_picture(p: vec2<i32>) -> bool {
    let side = fog.plan.w;
    return p.x >= 0 && p.y >= 0 && p.x < side && p.y < side;
}

// A pixel of the ring picture (straight alpha), transparent out of the picture.
fn pixel(p: vec2<i32>) -> vec4<f32> {
    if !in_picture(p) {
        return vec4<f32>(0.0);
    }
    return textureLoad(ring, p, 0);
}

// `source` over `dest`, straight alpha (`over` of `da_ui_model::fog`).
fn over(source: vec4<f32>, dest: vec4<f32>) -> vec4<f32> {
    let alpha = source.a + dest.a * (1.0 - source.a);
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }
    let rgb = (source.rgb * source.a + dest.rgb * dest.a * (1.0 - source.a)) / alpha;
    return vec4<f32>(rgb, alpha);
}

// The ring picture with its corner tiles filled (`fill_corners` of `da_ui_model::fog`).
fn filled(p: vec2<i32>) -> vec4<f32> {
    let base = pixel(p);
    let tile = fog.tile.x;
    let far = fog.plan.w - tile;
    var corner = vec2<i32>(-1, -1);
    if p.x < tile {
        corner.x = 0;
    } else if p.x >= far {
        corner.x = far;
    }
    if p.y < tile {
        corner.y = 0;
    } else if p.y >= far {
        corner.y = far;
    }
    if corner.x < 0 || corner.y < 0 {
        return base;
    }
    let u = p.x - corner.x;
    let v = p.y - corner.y;
    let across_x = select(far - tile, tile, corner.x == 0);
    let down_y = select(far - tile, tile, corner.y == 0);
    let across = pixel(vec2<i32>(across_x + tile - 1 - u, corner.y + v));
    var down = pixel(vec2<i32>(corner.x + u, down_y + tile - 1 - v));
    down.a *= fog.look.w;
    return over(base, over(down, across));
}

fn apply_rows(rows: array<vec4<f32>, 3>, rgb: vec3<f32>) -> vec3<f32> {
    let out = vec3<f32>(dot(rows[0].xyz, rgb), dot(rows[1].xyz, rgb), dot(rows[2].xyz, rgb));
    return clamp(out, vec3<f32>(0.0), vec3<f32>(1.0));
}

// The CSS filter of the fog content (`fog_filter` of `da_ui_model::fog`).
fn fog_filter(rgb: vec3<f32>) -> vec3<f32> {
    let sepia = apply_rows(fog.sepia, apply_rows(fog.gray, rgb));
    let contrast = fog.look.x;
    let c = clamp(contrast * sepia + vec3<f32>(0.5 - 0.5 * contrast), vec3<f32>(0.0), vec3<f32>(1.0));
    return clamp(fog.look.y * c, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn premultiplied(c: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(c.rgb * c.a, c.a);
}

@fragment
fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let block = vec2<i32>(floor(position.xy));
    let view = vec4<i32>(fog.origin_view.zw, fog.plan.x, fog.plan.x);
    let in_view = inside(block, view);
    let p = block - fog.origin_view.xy;
    var out = vec4<f32>(0.0);
    if fog.plan.y == 0 {
        if inside(block, fog.fog_rect) && !in_view {
            let mask = textureLoad(masks, block, 0);
            let shown = in_picture(p);
            var color = vec4<f32>(0.0);
            if mask.r > 0.5 {
                color = fog.parchment;
                if shown {
                    let content = filled(p);
                    color = over(vec4<f32>(fog_filter(content.rgb), content.a * fog.look.z), color);
                }
            }
            if mask.g > 0.5 && shown {
                color = over(filled(p), color);
            }
            if color.a > 0.0 {
                out = premultiplied(color);
            }
        }
        for (var i = 0; i < fog.plan.z; i++) {
            if inside(block, fog.closed[i]) && !in_view {
                let bar = premultiplied(pixel(p));
                out = bar + out * (1.0 - bar.a);
            }
        }
    } else if fog.plan.y == 1 {
        let bar = premultiplied(pixel(p));
        out = bar + out * (1.0 - bar.a);
    }
    if in_view {
        out = premultiplied(pixel(p));
    }
    return out;
}
