// The ring picture in straight RGBA from the palette indexes of `tiles.wgsl`: the color of
// the index where green is 1, transparent black where it is 0.

@group(1) @binding(0) var indexes: texture_2d<f32>;
@group(1) @binding(1) var palette: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = textureLoad(indexes, vec2<i32>(floor(position.xy)), 0);
    if pixel.g < 0.5 {
        return vec4<f32>(0.0);
    }
    let index = i32(round(pixel.r * 255.0));
    return vec4<f32>(textureLoad(palette, vec2<i32>(index, 0), 0).rgb, 1.0);
}
