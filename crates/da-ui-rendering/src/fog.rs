//! Draws the play area with its ring into a picture of the play-area canvas: the clear 9 × 9
//! view with no change, and around it the fog, the walls and the black bars of the ring style
//! of the core ([`PlayAreaRing`], made by `da_render::play_area_ring_frame`). Port of
//! `web/ui/fog/renderer.js` (git history). The math is in [`da_ui_model::fog`].
//!
//! The result is two pictures, so that a phone makes few pixels for each game tick:
//! - The blocks ([`FogRenderer::texture`]): one pixel for each block of the [`BlockGrid`] (one
//!   game pixel): the fog, the black bars and the clear view. The back end scales it up with
//!   nearest sampling (`da_ui_model::hud`, the play area). The 9 × 9 rule: the pixels of the
//!   clear view are the pixels of the game picture at the integer scale, with no effect.
//! - The stripes of the walls ([`FogRenderer::stripes_texture`]) over the whole canvas: the
//!   scene draws the walls with them (`da_ui_model::fog::wall_items`), with the shadow and the
//!   no-entry mark. [`FogRenderer::draw`] draws the same walls on the CPU, for the tests.
//!
//! The masks change only when the canvas changes, so [`FogRenderer`] keeps them.
//! [`FogRenderer::draw`] puts the two pictures together at the canvas size, as a back end
//! shows them.

use da_ui_model::IntRect;

use crate::Texture;
use da_ui_model::fog::{
    BlockGrid, FOG_LOOK, FogMasks, PlayAreaRing, PlayCanvas, RING_PICTURE, RingPlan, RingRegions,
    SideRegion, border_dashes, fill_corners, fog_filter, fog_masks, look, no_entry_mark,
    outside_view, over, ring_plan, ring_regions, ring_walls, to_floats, wall_metrics, wall_shadow,
    wall_stripes,
};
use da_ui_model::fog::{RingStyle, RingZone};
use tiny_skia::{
    ColorU8, FillRule, Paint, PathBuilder, Pixmap, PremultipliedColorU8, Stroke, Transform,
};

/// Draws the play area of one canvas. Make a new one when the canvas changes.
#[derive(Clone, Debug)]
pub struct FogRenderer {
    canvas: PlayCanvas,
    masks: FogMasks,
    /// The wall stripes at 45° over the whole canvas.
    wall: Pixmap,
    /// The blocks of the last ring of [`Self::texture`].
    last: Option<LastBlocks>,
}

/// Blocks and the ring that made them. The blocks out of the view depend only on the ring
/// out of the view, which often stays the same from one game tick to the next.
#[derive(Clone, Debug)]
struct LastBlocks {
    style: RingStyle,
    zone: Option<RingZone>,
    border_lines: bool,
    rgba: Vec<u8>,
    blocks: Pixmap,
}

impl FogRenderer {
    /// The renderer of `canvas`; `None` when the canvas has no pixel.
    #[must_use]
    pub fn new(canvas: PlayCanvas) -> Option<Self> {
        let width = u32::try_from(canvas.width).ok()?;
        let height = u32::try_from(canvas.height).ok()?;
        let mut wall = Pixmap::new(width, height)?;
        wall.fill(color(look::WALL_DARK));
        let mut paint = Paint::default();
        paint.set_color(color(look::WALL_LIGHT));
        for stripe in wall_stripes(canvas.width, canvas.height, wall_metrics(&canvas).stripe) {
            let mut path = PathBuilder::new();
            let [first, rest @ ..] = stripe.map(|(x, y)| (to_f32(x), to_f32(y)));
            path.move_to(first.0, first.1);
            for (x, y) in rest {
                path.line_to(x, y);
            }
            path.close();
            if let Some(path) = path.finish() {
                wall.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        Some(Self {
            canvas,
            masks: fog_masks(&canvas, FOG_LOOK.seed),
            wall,
            last: None,
        })
    }

    #[must_use]
    pub fn canvas(&self) -> &PlayCanvas {
        &self.canvas
    }

    #[must_use]
    pub fn masks(&self) -> &FogMasks {
        &self.masks
    }

    /// The play area of `ring` as a pixmap of the canvas size (premultiplied alpha): the
    /// blocks at the scale of the canvas with the walls over them.
    ///
    /// # Panics
    /// Never: [`Self::new`] checked the size.
    #[must_use]
    pub fn draw(&self, ring: &PlayAreaRing) -> Pixmap {
        let width = u32::try_from(self.canvas.width).unwrap_or(1);
        let height = u32::try_from(self.canvas.height).unwrap_or(1);
        let mut out = Pixmap::new(width, height).expect("the size of the canvas");
        let blocks = self.blocks(ring);
        let grid = &self.masks.grid;
        let block = self.canvas.block;
        let columns = usize::try_from(grid.columns).unwrap_or(0);
        let width = usize::try_from(width).unwrap_or(0);
        let pixels = out.pixels_mut();
        for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
            let y = i32::try_from(y).unwrap_or(0);
            let source = usize::try_from((y - grid.y).div_euclid(block)).unwrap_or(0) * columns;
            for (x, pixel) in row.iter_mut().enumerate() {
                let x = i32::try_from(x).unwrap_or(0);
                let column = usize::try_from((x - grid.x).div_euclid(block)).unwrap_or(0);
                *pixel = blocks.pixels()[source + column];
            }
        }
        if let Some(walls) = self.walls(ring.style, ring.zone) {
            for (pixel, wall) in out.pixels_mut().iter_mut().zip(walls.pixels()) {
                *pixel = blend(*wall, *pixel);
            }
        }
        out
    }

    /// The blocks of `ring` (premultiplied alpha): one pixel for each block of the
    /// [`BlockGrid`].
    ///
    /// # Panics
    /// Never: [`Self::new`] checked the size.
    #[must_use]
    pub fn blocks(&self, ring: &PlayAreaRing) -> Pixmap {
        let mut out = self.ring_blocks(ring);
        self.put_view(&mut out, &Picture::of(ring));
        out
    }

    /// The blocks of `ring` out of the view.
    fn ring_blocks(&self, ring: &PlayAreaRing) -> Pixmap {
        let grid = &self.masks.grid;
        let mut out = Pixmap::new(
            u32::try_from(grid.columns).unwrap_or(1).max(1),
            u32::try_from(grid.rows).unwrap_or(1).max(1),
        )
        .expect("the size of the grid");
        let picture = Picture::of(ring);
        let everything = IntRect::new(0, 0, out.width(), out.height());
        match ring_plan(ring.style, ring.zone) {
            RingPlan::Fog(zone) => {
                let regions = ring_regions(&zone, grid.ring_origin(), 1, grid.columns, grid.rows);
                self.draw_fog(&mut out, &picture, &regions, ring.border_lines);
                for bar in &regions.closed {
                    for part in outside_view(bar.rect, grid.view()) {
                        self.draw_ring(&mut out, &picture, part);
                    }
                }
            }
            // Black bars and the door effect: the opaque black ring of the core, with no fog.
            RingPlan::Opaque => self.draw_ring(&mut out, &picture, everything),
            RingPlan::Empty => {}
        }
        out
    }

    /// The clear view over `out`, with no effect: the pixels of the game.
    fn put_view(&self, out: &mut Pixmap, picture: &Picture) {
        let grid = &self.masks.grid;
        let view = grid.view();
        let (origin_x, origin_y) = grid.ring_origin();
        let columns = grid.columns;
        let pixels = out.pixels_mut();
        for row in view.y..view.y + view.size {
            for column in view.x..view.x + view.size {
                if let Ok(index) = usize::try_from(row * columns + column)
                    && let Some(pixel) = pixels.get_mut(index)
                {
                    *pixel = picture
                        .pixel(column - origin_x, row - origin_y)
                        .unwrap_or(PremultipliedColorU8::TRANSPARENT);
                }
            }
        }
    }

    /// Whether `ring` has the pixels and the plan of the ring of `last` out of the view.
    fn same_ring_out_of_view(&self, last: &LastBlocks, ring: &PlayAreaRing) -> bool {
        if (last.style, last.zone, last.border_lines) != (ring.style, ring.zone, ring.border_lines)
            || last.rgba.len() != ring.picture.rgba.len()
        {
            return false;
        }
        let grid = &self.masks.grid;
        let row_bytes = usize::try_from(RING_PICTURE).unwrap_or(0) * 4;
        let start = usize::try_from(grid.view_row - grid.ring_origin().1).unwrap_or(0);
        let size = usize::try_from(grid.view().size).unwrap_or(0);
        let (left, right) = (start * 4, (start + size) * 4);
        last.rgba
            .chunks_exact(row_bytes)
            .zip(ring.picture.rgba.chunks_exact(row_bytes))
            .enumerate()
            .all(|(row, (old, new))| {
                if (start..start + size).contains(&row) {
                    old[..left] == new[..left] && old[right..] == new[right..]
                } else {
                    old == new
                }
            })
    }

    /// The walls of a ring of `style` and `zone` as a pixmap of the canvas size,
    /// transparent where no wall is; `None` when the ring has no wall.
    #[must_use]
    pub fn walls(&self, style: RingStyle, zone: Option<RingZone>) -> Option<Pixmap> {
        let walls = ring_walls(&self.canvas, style, zone);
        if walls.is_empty() {
            return None;
        }
        let width = u32::try_from(self.canvas.width).ok()?;
        let height = u32::try_from(self.canvas.height).ok()?;
        let mut out = Pixmap::new(width, height)?;
        for wall in &walls {
            self.draw_wall(&mut out, wall);
        }
        // The clear view stays clear: the no-entry mark may reach into it.
        fill(
            &mut out,
            self.canvas.view_rect(),
            PremultipliedColorU8::TRANSPARENT,
        );
        Some(out)
    }

    /// The blocks of `ring` as a [`Texture`] of the grid size, made again out of the view only
    /// when the ring there changed. The UI puts it in the slot of
    /// [`da_ui_model::TextureId::GameView`] and shows it at the scale of the canvas.
    #[must_use]
    pub fn texture(&mut self, ring: &PlayAreaRing) -> Option<Texture> {
        let mut last = match self.last.take() {
            Some(last) if self.same_ring_out_of_view(&last, ring) => last,
            _ => LastBlocks {
                style: ring.style,
                zone: ring.zone,
                border_lines: ring.border_lines,
                rgba: ring.picture.rgba.clone(),
                blocks: self.ring_blocks(ring),
            },
        };
        self.put_view(&mut last.blocks, &Picture::of(ring));
        let blocks = &last.blocks;
        // Premultiplied as drawn: no pass over the pixels (a phone makes one picture for
        // each game tick).
        let texture =
            Texture::premultiplied(blocks.width(), blocks.height(), blocks.data().to_vec());
        self.last = Some(last);
        texture
    }

    /// The stripes of the walls over the whole canvas, as a [`Texture`] for the slot of
    /// [`da_ui_model::TextureId::GameWalls`]. The scene draws the walls with it
    /// ([`da_ui_model::fog::wall_items`]); it changes only with the canvas.
    #[must_use]
    pub fn stripes_texture(&self) -> Option<Texture> {
        Texture::premultiplied(
            self.wall.width(),
            self.wall.height(),
            self.wall.data().to_vec(),
        )
    }

    /// The fog over the ring, one pixel for each block. With `border_lines`, the dashed
    /// border lines of the next zones go over the fog.
    fn draw_fog(
        &self,
        out: &mut Pixmap,
        picture: &Picture,
        regions: &RingRegions,
        border_lines: bool,
    ) {
        let FogMasks { grid, fog, color } = &self.masks;
        let filled = fill_corners(picture.rgba);
        // The fog color of a pixel of the picture, made only for the fog blocks.
        let sepia = |[r, g, b, a]: [f32; 4]| {
            let [r, g, b] = fog_filter([r, g, b]);
            [r, g, b, a * look::SEPIA_ALPHA]
        };
        let ring_at = grid.ring_origin();
        let mut lines = vec![false; grid.len()];
        if border_lines {
            for dash in border_dashes(&self.canvas, grid, &regions.lines) {
                for_each_in(dash, grid, |index, _, _| lines[index] = true);
            }
        }
        let line = to_floats(look::BORDER_LINE);
        let parchment = to_floats(look::PARCHMENT);
        let sample = |layer: &[[f32; 4]], column: i32, row: i32| {
            let (x, y) = (column - ring_at.0, row - ring_at.1);
            let inside = (0..RING_PICTURE).contains(&x) && (0..RING_PICTURE).contains(&y);
            inside.then(|| layer[usize::try_from(y * RING_PICTURE + x).unwrap_or(0)])
        };
        let pixels = out.pixels_mut();
        for part in outside_view(regions.fog, grid.view()) {
            for_each_in(part, grid, |index, column, row| {
                let mut pixel = [0.0; 4];
                if fog[index] != 0 {
                    pixel = parchment;
                    if let Some(content) = sample(&filled, column, row) {
                        pixel = over(sepia(content), pixel);
                    }
                }
                if color[index] != 0
                    && let Some(content) = sample(&filled, column, row)
                {
                    pixel = over(content, pixel);
                }
                if fog[index] != 0 && lines[index] {
                    pixel = over(line, pixel);
                }
                if pixel[3] > 0.0 {
                    pixels[index] = premultiplied(pixel);
                }
            });
        }
    }

    /// Puts the ring picture over the blocks of `area`.
    fn draw_ring(&self, out: &mut Pixmap, picture: &Picture, area: IntRect) {
        let (origin_x, origin_y) = self.masks.grid.ring_origin();
        for_each_pixel(out, area, |pixel, x, y| {
            if let Some(source) = picture.pixel(x - origin_x, y - origin_y) {
                *pixel = blend(source, *pixel);
            }
        });
    }

    /// A wall: the stripes and the shadow outside the view, then the no-entry mark.
    fn draw_wall(&self, out: &mut Pixmap, wall: &SideRegion) {
        let metrics = wall_metrics(&self.canvas);
        let parts = outside_view(wall.rect, self.canvas.view);
        if parts.is_empty() {
            return;
        }
        let shadow = wall_shadow(wall, metrics.shadow);
        let shadow_color = color_u8(look::WALL_SHADOW);
        let width = self.canvas.width;
        for part in &parts {
            let stripes = self.wall.pixels();
            for_each_pixel(out, *part, |pixel, x, y| {
                let index = usize::try_from(y * width + x).unwrap_or(0);
                *pixel = blend(stripes[index], *pixel);
            });
            if let Some(strip) = shadow.intersection(part) {
                fill(out, strip, shadow_color);
            }
        }
        if let Some((x, y, side)) = no_entry_mark(wall, self.canvas.view, &metrics) {
            draw_no_entry(out, x, y, side);
        }
    }
}

/// The ring picture of the core, with its size checked.
struct Picture<'a> {
    rgba: &'a [u8],
}

impl<'a> Picture<'a> {
    /// The picture of `ring`; a picture of the wrong size shows nothing.
    fn of(ring: &'a PlayAreaRing) -> Self {
        let side = usize::try_from(RING_PICTURE).unwrap_or(0);
        let picture = &ring.picture;
        let right_size = picture.width == side
            && picture.height == side
            && picture.rgba.len() == side * side * 4;
        Self {
            rgba: if right_size { &picture.rgba } else { &[] },
        }
    }

    /// The pixel at (`x`, `y`) of the picture, premultiplied.
    fn pixel(&self, x: i32, y: i32) -> Option<PremultipliedColorU8> {
        if !(0..RING_PICTURE).contains(&x) || !(0..RING_PICTURE).contains(&y) {
            return None;
        }
        let at = usize::try_from((y * RING_PICTURE + x) * 4).ok()?;
        let p = self.rgba.get(at..at + 4)?;
        Some(ColorU8::from_rgba(p[0], p[1], p[2], p[3]).premultiply())
    }
}

/// The no-entry mark: a circle with a slash, as an SVG of 24 units with a stroke of 2.5,
/// centered at (`x`, `y`) with sides of `side` px.
fn draw_no_entry(out: &mut Pixmap, x: f64, y: f64, side: f64) {
    let mut path = PathBuilder::new();
    path.push_circle(12.0, 12.0, 9.0);
    path.move_to(5.6, 5.6);
    path.line_to(18.4, 18.4);
    let Some(path) = path.finish() else {
        return;
    };
    let unit = to_f32(side / look::NO_ENTRY_UNITS);
    let transform = Transform::from_row(
        unit,
        0.0,
        0.0,
        unit,
        to_f32(x - side / 2.0),
        to_f32(y - side / 2.0),
    );
    let mut paint = Paint::default();
    paint.set_color(color(look::NO_ENTRY));
    let stroke = Stroke {
        width: 2.5,
        ..Stroke::default()
    };
    out.stroke_path(&path, &paint, &stroke, transform, None);
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "canvas coordinates are far inside the f32 range"
)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

fn color(rgba: da_ui_model::Rgba) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(rgba.r, rgba.g, rgba.b, rgba.a)
}

fn color_u8(rgba: da_ui_model::Rgba) -> PremultipliedColorU8 {
    ColorU8::from_rgba(rgba.r, rgba.g, rgba.b, rgba.a).premultiply()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 0..=255 first"
)]
fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A straight float color as a premultiplied pixel.
fn premultiplied(pixel: [f32; 4]) -> PremultipliedColorU8 {
    let [r, g, b, a] = pixel.map(byte);
    ColorU8::from_rgba(r, g, b, a).premultiply()
}

/// `source` over `dest`, both premultiplied.
fn blend(source: PremultipliedColorU8, dest: PremultipliedColorU8) -> PremultipliedColorU8 {
    match source.alpha() {
        u8::MAX => source,
        0 => dest,
        alpha => {
            let rest = u16::from(u8::MAX - alpha);
            let mix = |s: u8, d: u8| {
                let value = u16::from(s) + (u16::from(d) * rest + 127) / 255;
                u8::try_from(value).unwrap_or(u8::MAX)
            };
            PremultipliedColorU8::from_rgba(
                mix(source.red(), dest.red()),
                mix(source.green(), dest.green()),
                mix(source.blue(), dest.blue()),
                mix(source.alpha(), dest.alpha()),
            )
            .unwrap_or(source)
        }
    }
}

/// Calls `paint` for each pixel of `area` inside `out`, with its canvas position.
fn for_each_pixel(
    out: &mut Pixmap,
    area: IntRect,
    mut paint: impl FnMut(&mut PremultipliedColorU8, i32, i32),
) {
    let width = i32::try_from(out.width()).unwrap_or(0);
    let height = i32::try_from(out.height()).unwrap_or(0);
    let Some(area) = area.intersection(&IntRect::new(0, 0, out.width(), out.height())) else {
        return;
    };
    let right = (area.x + area.width.cast_signed()).min(width);
    let bottom = (area.y + area.height.cast_signed()).min(height);
    let pixels = out.pixels_mut();
    for y in area.y..bottom {
        for x in area.x..right {
            if let Ok(index) = usize::try_from(y * width + x) {
                paint(&mut pixels[index], x, y);
            }
        }
    }
}

/// Sets each pixel of `area` inside `out` to `pixel`, one row slice at a time.
fn fill(out: &mut Pixmap, area: IntRect, pixel: PremultipliedColorU8) {
    let width = out.width();
    let Some(area) = area.intersection(&IntRect::new(0, 0, width, out.height())) else {
        return;
    };
    let width = usize::try_from(width).unwrap_or(0);
    let (left, right) = (
        usize::try_from(area.x).unwrap_or(0),
        usize::try_from(area.x).unwrap_or(0) + usize::try_from(area.width).unwrap_or(0),
    );
    let pixels = out.pixels_mut();
    for y in area.y..area.y + area.height.cast_signed() {
        let row = usize::try_from(y).unwrap_or(0) * width;
        pixels[row + left..row + right].fill(pixel);
    }
}

/// Calls `visit` with the index, the column and the row of each block of `area` inside the
/// grid.
fn for_each_in(area: IntRect, grid: &BlockGrid, mut visit: impl FnMut(usize, i32, i32)) {
    let Some(area) = area.intersection(&IntRect::new(
        0,
        0,
        grid.columns.max(0).cast_unsigned(),
        grid.rows.max(0).cast_unsigned(),
    )) else {
        return;
    };
    for row in area.y..area.y + area.height.cast_signed() {
        for column in area.x..area.x + area.width.cast_signed() {
            if let Ok(index) = usize::try_from(row * grid.columns + column) {
                visit(index, column, row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_keeps_opaque_sources_and_mixes_the_others() {
        let red = ColorU8::from_rgba(255, 0, 0, 255).premultiply();
        let half_blue = ColorU8::from_rgba(0, 0, 255, 128).premultiply();
        assert_eq!(blend(red, half_blue), red);
        assert_eq!(blend(PremultipliedColorU8::TRANSPARENT, red), red);
        let mixed = blend(half_blue, red);
        assert_eq!((mixed.red(), mixed.blue(), mixed.alpha()), (127, 128, 255));
    }
}
