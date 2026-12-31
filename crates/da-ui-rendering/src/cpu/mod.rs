//! The CPU back end: draws a [`Scene`] into an opaque RGBA8 buffer with `tiny-skia`.
//!
//! It draws only the damaged rects. For each rect it draws into a pixmap of the rect size,
//! with all items moved by the rect origin, so that no work is done outside the rect. Each
//! part is clipped to its bounds, in a full frame as well as in a dirty rect, so both give
//! the same pixels.

pub(crate) mod effects;
pub(crate) mod geometry;
mod paint;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use da_ui_model::{
    CacheKey, Damage, DrawItem, Image, ImageShadow, IntRect, Layer, LineCap, LineJoin, NoiseKind,
    Paint as ScenePaint, Part, PointF, RectF, Scene, Shadow, Shape, TextLine, TextureId,
};
use tiny_skia::{
    Color, FilterQuality, Mask, Paint, Pattern, Pixmap, PixmapPaint, Rect, Shader, SpreadMode,
    Transform,
};

use crate::draw::{RenderError, Renderer, Texture, TextureSlot};
use crate::recent::{MASK_BUDGET_BYTES, Recent};
use crate::text::Text;
use effects::ShadowMask;
use paint::PaintTextures;

/// The extra pixels drawn around each dirty rect. `tiny-skia` gives other anti-aliasing on
/// the edge rows of a pixmap, so the pixels on the work edge are not kept.
const WORK_MARGIN: u32 = 4;

/// The CPU back end. The frame is opaque: the background under all parts is black.
pub struct CpuRenderer {
    frame: Option<Pixmap>,
    textures: HashMap<TextureSlot, Pixmap>,
    /// The slots of the [`Texture::smooth`] ones.
    smooth: HashSet<TextureSlot>,
    paints: PaintTextures,
    text: Option<Rc<Text>>,
    shadows: HashMap<CacheKey, ShadowMask>,
    /// The masks of [`DrawItem::ImageShadow`], with the texture slot of their picture.
    image_shadows: HashMap<CacheKey, (TextureSlot, ShadowMask)>,
    layers: HashMap<CacheKey, CachedLayer>,
    scaled: HashMap<ScaledKey, Pixmap>,
    /// The frames that used each kept shadow mask.
    recent: Recent,
}

/// A drawn layer: the pixels of the part bounds, filter applied, opacity not applied.
struct CachedLayer {
    bounds: IntRect,
    pixmap: Pixmap,
}

/// The first step of a rotated image: the source scaled with nearest to the size of `dest`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ScaledKey {
    texture: TextureId,
    source: IntRect,
    width: u32,
    height: u32,
}

/// Where the items of one part draw.
#[derive(Clone, Copy)]
struct Surface {
    /// The scene pixel at pixel `(0, 0)` of the target.
    origin: (i32, i32),
    /// The bounds of the part (a cached layer covers them).
    bounds: IntRect,
}

impl Surface {
    #[expect(
        clippy::cast_precision_loss,
        reason = "scene coordinates are far below 2^24"
    )]
    fn transform(self) -> Transform {
        Transform::from_translate(-self.origin.0 as f32, -self.origin.1 as f32)
    }
}

impl Default for CpuRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuRenderer {
    /// Drops the shadow masks and the scaled pictures made from the texture of `slot`.
    fn forget_texture_uses(&mut self, slot: TextureSlot) {
        self.image_shadows.retain(|_, (used, _)| *used != slot);
        self.scaled
            .retain(|key, _| TextureSlot::from(key.texture) != slot);
    }

    #[must_use]
    pub fn new() -> Self {
        Self {
            frame: None,
            textures: HashMap::new(),
            smooth: HashSet::new(),
            paints: PaintTextures::new(),
            text: None,
            shadows: HashMap::new(),
            image_shadows: HashMap::new(),
            layers: HashMap::new(),
            scaled: HashMap::new(),
            recent: Recent::new(),
        }
    }

    /// The fonts for [`DrawItem::Text`]. With no fonts, text draws nothing.
    pub fn set_text(&mut self, text: Rc<Text>) {
        self.text = Some(text);
    }

    /// Device pixels for each CSS pixel. The noise textures use it for their frequencies.
    pub fn set_device_pixel_ratio(&mut self, ratio: f32) {
        self.paints.set_scale(ratio);
        // The noise is slow to make: make it now, not in the first frame that shows it.
        self.paints.prepare(&ScenePaint::Noise {
            kind: NoiseKind::Leather,
            opacity: u8::MAX,
        });
    }

    /// The last frame: opaque RGBA8 pixels, row by row (premultiplied and straight alpha are
    /// the same for opaque pixels). `None` before the first frame.
    #[must_use]
    pub fn frame(&self) -> Option<&Pixmap> {
        self.frame.as_ref()
    }

    fn draw_rect(&mut self, scene: &Scene, rect: IntRect) -> Option<Pixmap> {
        let mut target = Pixmap::new(rect.width, rect.height)?;
        target.fill(Color::BLACK);
        for part in &scene.parts {
            let Some(visible) = part.bounds.intersection(&rect) else {
                continue;
            };
            let surface = Surface {
                origin: (rect.x, rect.y),
                bounds: part.bounds,
            };
            let clip = if visible == rect {
                None
            } else {
                rect_mask(rect.width, rect.height, visible, surface)
            };
            self.draw_part(part, &mut target, surface, clip);
        }
        Some(target)
    }

    fn draw_part(
        &mut self,
        part: &Part,
        target: &mut Pixmap,
        surface: Surface,
        clip: Option<Mask>,
    ) {
        self.draw_items(&part.items, target, surface, clip);
    }

    fn draw_items(
        &mut self,
        items: &[DrawItem],
        base: &mut Pixmap,
        surface: Surface,
        clip: Option<Mask>,
    ) {
        let mut clips = vec![clip];
        let mut layers: Vec<(Pixmap, Layer)> = Vec::new();
        let mut index = 0;
        while let Some(item) = items.get(index) {
            index += 1;
            let mask = clips.last().and_then(Option::as_ref);
            let target = layers.last_mut().map_or(&mut *base, |(pixmap, _)| pixmap);
            match item {
                DrawItem::Lift(_) => {}
                DrawItem::FillRect { rect, color } => {
                    let paint = Paint {
                        shader: Shader::SolidColor(paint::color(*color)),
                        anti_alias: false,
                        ..Paint::default()
                    };
                    if let Some(rect) = geometry::to_rect((*rect).into()) {
                        target.fill_rect(rect, &paint, surface.transform(), mask);
                    }
                }
                DrawItem::Fill { shape, paint } => {
                    let Some((path, rule)) = geometry::path(shape) else {
                        continue;
                    };
                    self.paints.prepare(paint);
                    if let Some(shader) = self.paints.shader(paint) {
                        let paint = Paint {
                            shader,
                            ..Paint::default()
                        };
                        target.fill_path(&path, &paint, rule, surface.transform(), mask);
                    }
                }
                DrawItem::Stroke { shape, stroke } => {
                    let Some((path, _)) = geometry::path(shape) else {
                        continue;
                    };
                    self.paints.prepare(&stroke.paint);
                    if let Some(shader) = self.paints.shader(&stroke.paint) {
                        let paint = Paint {
                            shader,
                            ..Paint::default()
                        };
                        target.stroke_path(
                            &path,
                            &paint,
                            &to_stroke(stroke),
                            surface.transform(),
                            mask,
                        );
                    }
                }
                DrawItem::Image(image) => self.draw_image(image, target, surface, mask),
                DrawItem::Text(line) => self.draw_text(line, target, surface, mask),
                DrawItem::Shadow(shadow) => self.draw_shadow(shadow, target, surface, mask),
                DrawItem::ImageShadow(shadow) => {
                    self.draw_image_shadow(shadow, target, surface, mask);
                }
                DrawItem::PushClip(shape) => {
                    let next = clip_mask(target.width(), target.height(), mask, shape, surface);
                    clips.push(next);
                }
                DrawItem::PopClip => {
                    clips.pop();
                }
                DrawItem::PushLayer(layer) => {
                    if layer.cache.is_some() || layer.transform.is_some() {
                        let end = index + matching_pop(&items[index..]);
                        self.draw_bounds_layer(*layer, &items[index..end], target, surface, mask);
                        index = end + 1;
                    } else if let Some(pixmap) = Pixmap::new(target.width(), target.height()) {
                        layers.push((pixmap, *layer));
                    }
                }
                DrawItem::Backdrop(backdrop) => {
                    let rect = IntRect::new(
                        backdrop.rect.x - surface.origin.0,
                        backdrop.rect.y - surface.origin.1,
                        backdrop.rect.width,
                        backdrop.rect.height,
                    );
                    effects::backdrop(target, rect, backdrop.sigma, backdrop.tint, mask);
                }
                DrawItem::PopLayer => {
                    if let Some((mut pixmap, layer)) = layers.pop() {
                        effects::finish_layer(&mut pixmap, layer, surface.origin.1);
                        let below = layers.last_mut().map_or(&mut *base, |(pixmap, _)| pixmap);
                        below.draw_pixmap(
                            0,
                            0,
                            pixmap.as_ref(),
                            &opacity(layer.opacity),
                            Transform::identity(),
                            None,
                        );
                    }
                }
            }
        }
    }

    /// A layer that a cache keeps or that turns: its items draw over all the part bounds, so
    /// that a dirty rect gets the same pixels as a full frame.
    fn draw_bounds_layer(
        &mut self,
        layer: Layer,
        items: &[DrawItem],
        target: &mut Pixmap,
        surface: Surface,
        mask: Option<&Mask>,
    ) {
        let bounds = surface.bounds;
        let fresh;
        let pixmap = if let Some(key) = layer.cache {
            if self
                .layers
                .get(&key)
                .is_none_or(|cached| cached.bounds != bounds)
            {
                let Some(pixmap) = self.bounds_pixmap(layer, items, bounds) else {
                    return;
                };
                self.layers.insert(key, CachedLayer { bounds, pixmap });
            }
            let Some(cached) = self.layers.get(&key) else {
                return;
            };
            &cached.pixmap
        } else {
            let Some(pixmap) = self.bounds_pixmap(layer, items, bounds) else {
                return;
            };
            fresh = pixmap;
            &fresh
        };
        let mut paint = opacity(layer.opacity);
        #[expect(
            clippy::cast_precision_loss,
            reason = "scene coordinates are far below 2^24"
        )]
        let turn = layer.transform.map_or(Transform::identity(), |transform| {
            paint.quality = FilterQuality::Bilinear;
            let (x, y) = (
                transform.center.x - surface.origin.0 as f32,
                transform.center.y - surface.origin.1 as f32,
            );
            Transform::from_translate(x + transform.offset.x, y + transform.offset.y)
                .pre_concat(Transform::from_rotate(transform.degrees))
                .pre_concat(Transform::from_scale(transform.scale, transform.scale))
                .pre_concat(Transform::from_translate(-x, -y))
        });
        target.draw_pixmap(
            bounds.x - surface.origin.0,
            bounds.y - surface.origin.1,
            pixmap.as_ref(),
            &paint,
            turn,
            mask,
        );
    }

    /// The items of a layer drawn over `bounds`, with the filter of the layer.
    fn bounds_pixmap(
        &mut self,
        layer: Layer,
        items: &[DrawItem],
        bounds: IntRect,
    ) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(bounds.width, bounds.height)?;
        let inner = Surface {
            origin: (bounds.x, bounds.y),
            bounds,
        };
        self.draw_items(items, &mut pixmap, inner, None);
        effects::finish_layer(&mut pixmap, layer, bounds.y);
        Some(pixmap)
    }

    fn draw_image(
        &mut self,
        image: &Image,
        target: &mut Pixmap,
        surface: Surface,
        mask: Option<&Mask>,
    ) {
        let slot = TextureSlot::from(image.texture);
        let Some(texture) = self.textures.get(&slot) else {
            return;
        };
        let inside = IntRect::new(0, 0, texture.width(), texture.height());
        if image.source.intersection(&inside) != Some(image.source) || image.dest.is_empty() {
            return;
        }
        let opacity = f32::from(image.opacity) / 255.0;
        #[expect(
            clippy::cast_precision_loss,
            reason = "picture sizes are far below 2^24"
        )]
        let (sx, sy) = (
            image.dest.width as f32 / image.source.width as f32,
            image.dest.height as f32 / image.source.height as f32,
        );
        let dest = geometry::to_rect(image.dest.into());
        #[expect(
            clippy::cast_precision_loss,
            reason = "picture sizes are far below 2^24"
        )]
        let to_dest = Transform::from_row(
            sx,
            0.0,
            0.0,
            sy,
            image.dest.x as f32 - image.source.x as f32 * sx,
            image.dest.y as f32 - image.source.y as f32 * sy,
        );
        if image.rotation_deg == 0.0 {
            let quality = if self.smooth.contains(&slot) {
                FilterQuality::Bilinear
            } else {
                FilterQuality::Nearest
            };
            let paint = Paint {
                shader: Pattern::new(texture.as_ref(), SpreadMode::Pad, quality, opacity, to_dest),
                anti_alias: false,
                ..Paint::default()
            };
            if let Some(dest) = dest {
                target.fill_rect(dest, &paint, surface.transform(), mask);
            }
            return;
        }
        let key = ScaledKey {
            texture: image.texture,
            source: image.source,
            width: image.dest.width,
            height: image.dest.height,
        };
        let scaled = match self.scaled.entry(key) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let Some(scaled) = scale_nearest(texture, image.source, key.width, key.height)
                else {
                    return;
                };
                entry.insert(scaled)
            }
        };
        let center = RectF::from(image.dest).center();
        #[expect(
            clippy::cast_precision_loss,
            reason = "picture sizes are far below 2^24"
        )]
        let place = Transform::from_rotate_at(image.rotation_deg, center.x, center.y)
            .pre_translate(image.dest.x as f32, image.dest.y as f32);
        let paint = Paint {
            shader: Pattern::new(
                scaled.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bilinear,
                opacity,
                Transform::identity(),
            ),
            ..Paint::default()
        };
        if let Some(all) = whole(key.width, key.height) {
            target.fill_rect(all, &paint, surface.transform().pre_concat(place), mask);
        }
    }

    fn draw_text(
        &self,
        line: &TextLine,
        target: &mut Pixmap,
        surface: Surface,
        mask: Option<&Mask>,
    ) {
        let Some(text) = &self.text else {
            return;
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "scene coordinates are far below 2^24"
        )]
        let moved = TextLine {
            origin: PointF::new(
                line.origin.x - surface.origin.0 as f32,
                line.origin.y - surface.origin.1 as f32,
            ),
            ..line.clone()
        };
        text.draw_line(&mut target.as_mut(), &moved, mask);
    }

    fn draw_shadow(
        &mut self,
        shadow: &Shadow,
        target: &mut Pixmap,
        surface: Surface,
        mask: Option<&Mask>,
    ) {
        let cached = match self.shadows.entry(shadow.mask_key()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let Some(made) = ShadowMask::new(shadow) else {
                    return;
                };
                entry.insert(made)
            }
        };
        let Some((x, y)) = cached.origin(shadow) else {
            return;
        };
        let inset_clip;
        let mask = if shadow.inset {
            inset_clip = clip_mask(
                target.width(),
                target.height(),
                mask,
                &shadow.shape,
                surface,
            );
            inset_clip.as_ref()
        } else {
            mask
        };
        if let Some(colored) = cached.colored(shadow.color) {
            target.draw_pixmap(
                x - surface.origin.0,
                y - surface.origin.1,
                colored.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                mask,
            );
        }
    }

    fn draw_image_shadow(
        &mut self,
        shadow: &ImageShadow,
        target: &mut Pixmap,
        surface: Surface,
        mask: Option<&Mask>,
    ) {
        let slot = TextureSlot::from(shadow.image.texture);
        let cached = match self.image_shadows.entry(shadow.mask_key()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let Some(made) = self
                    .textures
                    .get(&slot)
                    .and_then(|texture| ShadowMask::of_image(texture, shadow))
                else {
                    return;
                };
                entry.insert((slot, made))
            }
        };
        let (x, y) = cached.1.image_origin(shadow);
        if let Some(colored) = cached.1.colored(shadow.color) {
            target.draw_pixmap(
                x - surface.origin.0,
                y - surface.origin.1,
                colored.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                mask,
            );
        }
    }

    /// Drops the cached pictures that `scene` does not name; the shadow masks stay while they
    /// fit in the budget of [`Recent`].
    fn keep_only_used(&mut self, scene: &Scene) {
        let mut shadows = HashSet::new();
        let mut layers = HashSet::new();
        let mut scaled = HashSet::new();
        let mut lines = Vec::new();
        for item in scene.items() {
            match item {
                DrawItem::Fill {
                    paint: ScenePaint::Lines(pattern),
                    ..
                } => lines.push(*pattern),
                DrawItem::Stroke { stroke, .. } => {
                    if let ScenePaint::Lines(pattern) = stroke.paint {
                        lines.push(pattern);
                    }
                }
                DrawItem::Shadow(shadow) => {
                    shadows.insert(shadow.mask_key());
                }
                DrawItem::ImageShadow(shadow) => {
                    shadows.insert(shadow.mask_key());
                }
                DrawItem::PushLayer(Layer {
                    cache: Some(key), ..
                }) => {
                    layers.insert(*key);
                }
                DrawItem::Image(image) if image.rotation_deg != 0.0 => {
                    scaled.insert(ScaledKey {
                        texture: image.texture,
                        source: image.source,
                        width: image.dest.width,
                        height: image.dest.height,
                    });
                }
                _ => {}
            }
        }
        let kept = self
            .shadows
            .iter()
            .map(|(key, mask)| (*key, mask.bytes()))
            .chain(
                self.image_shadows
                    .iter()
                    .map(|(key, (_, mask))| (*key, mask.bytes())),
            );
        let drop = self.recent.end_frame(&shadows, kept, MASK_BUDGET_BYTES);
        self.shadows.retain(|key, _| !drop.contains(key));
        self.image_shadows.retain(|key, _| !drop.contains(key));
        self.layers.retain(|key, _| layers.contains(key));
        self.scaled.retain(|key, _| scaled.contains(key));
        self.paints.keep_lines(&lines);
    }
}

/// The pixels of `texture`, premultiplied.
fn premultiplied_pixels(texture: Texture) -> Vec<u8> {
    let mut rgba = texture.rgba;
    if texture.premultiplied {
        return rgba;
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        if pixel[3] < 255 {
            let premultiplied =
                tiny_skia::ColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3]).premultiply();
            pixel[0] = premultiplied.red();
            pixel[1] = premultiplied.green();
            pixel[2] = premultiplied.blue();
        }
    }
    rgba
}

impl Renderer for CpuRenderer {
    fn set_texture(&mut self, id: TextureId, texture: Texture) {
        let Some(size) = tiny_skia::IntSize::from_wh(texture.width, texture.height) else {
            return;
        };
        let smooth = texture.smooth;
        let rgba = premultiplied_pixels(texture);
        if let Some(pixmap) = Pixmap::from_vec(rgba, size) {
            let slot = TextureSlot::from(id);
            self.forget_texture_uses(slot);
            self.textures.insert(slot, pixmap);
            if smooth {
                self.smooth.insert(slot);
            } else {
                self.smooth.remove(&slot);
            }
        }
    }

    fn set_texture_part(&mut self, id: TextureId, origin: (u32, u32), texture: Texture) {
        let slot = TextureSlot::from(id);
        let Some(pixmap) = self.textures.get_mut(&slot) else {
            return;
        };
        let width = pixmap.width();
        if !texture.fits_at(origin, (width, pixmap.height())) {
            return;
        }
        let part = Texture {
            width: texture.width,
            height: texture.height,
            rgba: premultiplied_pixels(texture),
            premultiplied: true,
            smooth: false,
        };
        part.copy_into(pixmap.data_mut(), width, origin);
        self.forget_texture_uses(slot);
    }

    fn remove_texture(&mut self, slot: TextureSlot) {
        self.textures.remove(&slot);
        self.smooth.remove(&slot);
        self.forget_texture_uses(slot);
    }

    fn render(&mut self, scene: &Scene, damage: &Damage) -> Result<Damage, RenderError> {
        scene.check().map_err(RenderError::Scene)?;
        let size_error = RenderError::Size {
            width: scene.width,
            height: scene.height,
        };
        let same_size = self
            .frame
            .as_ref()
            .is_some_and(|frame| (frame.width(), frame.height()) == (scene.width, scene.height));
        let mut damage = damage.clone();
        if !same_size {
            self.frame = Some(Pixmap::new(scene.width, scene.height).ok_or(size_error)?);
            damage = Damage::full(scene.width, scene.height);
        }
        damage.clip(scene.rect());
        let (damage, margin) = backdrop_damage(scene, &damage);
        self.keep_only_used(scene);
        for &rect in damage.rects() {
            let work = with_margin(rect, margin, scene.rect());
            let drawn = self.draw_rect(scene, work).ok_or(size_error)?;
            let frame = self.frame.as_mut().ok_or(size_error)?;
            copy_into(frame, &drawn, work, rect);
        }
        Ok(damage)
    }
}

fn to_stroke(stroke: &da_ui_model::Stroke) -> tiny_skia::Stroke {
    tiny_skia::Stroke {
        width: stroke.width,
        line_cap: match stroke.cap {
            LineCap::Butt => tiny_skia::LineCap::Butt,
            LineCap::Round => tiny_skia::LineCap::Round,
            LineCap::Square => tiny_skia::LineCap::Square,
        },
        line_join: match stroke.join {
            LineJoin::Miter => tiny_skia::LineJoin::Miter,
            LineJoin::Round => tiny_skia::LineJoin::Round,
            LineJoin::Bevel => tiny_skia::LineJoin::Bevel,
        },
        dash: stroke
            .dash
            .and_then(|dash| tiny_skia::StrokeDash::new(vec![dash.on, dash.off], dash.offset)),
        ..tiny_skia::Stroke::default()
    }
}

fn opacity(value: u8) -> PixmapPaint {
    PixmapPaint {
        opacity: f32::from(value) / 255.0,
        ..PixmapPaint::default()
    }
}

/// A mask of the target size: `rect` (scene pixels) is in, the rest is out.
fn rect_mask(width: u32, height: u32, rect: IntRect, surface: Surface) -> Option<Mask> {
    clip_mask(width, height, None, &Shape::Rect(rect.into()), surface)
}

/// The mask `current` ∩ `shape`, of the target size.
fn clip_mask(
    width: u32,
    height: u32,
    current: Option<&Mask>,
    shape: &Shape,
    surface: Surface,
) -> Option<Mask> {
    let mut mask = Mask::new(width, height)?;
    let Some((path, rule)) = geometry::path(shape) else {
        return Some(mask);
    };
    if let Some(current) = current {
        mask = current.clone();
        mask.intersect_path(&path, rule, true, surface.transform());
    } else {
        mask.fill_path(&path, rule, true, surface.transform());
    }
    Some(mask)
}

/// The index in `items` of the [`DrawItem::PopLayer`] that closes the layer opened just before
/// `items`. `Scene::check` makes sure that it exists.
pub(crate) fn matching_pop(items: &[DrawItem]) -> usize {
    let mut depth = 0usize;
    for (index, item) in items.iter().enumerate() {
        match item {
            DrawItem::PushLayer(_) => depth += 1,
            DrawItem::PopLayer if depth == 0 => return index,
            DrawItem::PopLayer => depth -= 1,
            _ => {}
        }
    }
    items.len()
}

/// The damage and the work margin with the backdrops of `scene`: a change near a backdrop
/// changes its blurred pixels up to its reach, and the blur of a pixel reads the pixels up
/// to its reach.
fn backdrop_damage(scene: &Scene, damage: &Damage) -> (Damage, u32) {
    let backdrops: Vec<_> = scene
        .items()
        .filter_map(|item| match item {
            DrawItem::Backdrop(backdrop) => Some(backdrop),
            _ => None,
        })
        .collect();
    let reach = backdrops
        .iter()
        .map(|backdrop| backdrop.reach())
        .max()
        .unwrap_or(0);
    let mut grown = Damage::default();
    for &rect in damage.rects() {
        grown.add(rect);
        for backdrop in &backdrops {
            if let Some(near) = outset(rect, backdrop.reach()).intersection(&backdrop.rect) {
                grown.add(near);
            }
        }
    }
    grown.clip(scene.rect());
    (grown, WORK_MARGIN + reach)
}

/// `rect` with `margin` px more on each side.
fn outset(rect: IntRect, margin: u32) -> IntRect {
    let shift = margin.cast_signed();
    IntRect::new(
        rect.x - shift,
        rect.y - shift,
        rect.width + 2 * margin,
        rect.height + 2 * margin,
    )
}

/// `rect` with `margin` px more on each side, inside `scene`.
fn with_margin(rect: IntRect, margin: u32, scene: IntRect) -> IntRect {
    outset(rect, margin).intersection(&scene).unwrap_or(rect)
}

/// Copies the pixels of `rect` from `drawn` (which covers `drawn_rect`) into `frame`.
fn copy_into(frame: &mut Pixmap, drawn: &Pixmap, drawn_rect: IntRect, rect: IntRect) {
    let index = |value: i32| usize::try_from(value).unwrap_or(0);
    let frame_stride = frame.width() as usize * 4;
    let drawn_stride = drawn.width() as usize * 4;
    let row = rect.width as usize * 4;
    let data = frame.data_mut();
    for line in 0..rect.height as usize {
        let to = (index(rect.y) + line) * frame_stride + index(rect.x) * 4;
        let from =
            (index(rect.y - drawn_rect.y) + line) * drawn_stride + index(rect.x - drawn_rect.x) * 4;
        data[to..to + row].copy_from_slice(&drawn.data()[from..from + row]);
    }
}

/// The rect `0, 0, width, height`.
#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes are far below 2^24"
)]
fn whole(width: u32, height: u32) -> Option<Rect> {
    Rect::from_xywh(0.0, 0.0, width as f32, height as f32)
}

/// `source` of `texture` scaled with nearest to `width × height`.
fn scale_nearest(texture: &Pixmap, source: IntRect, width: u32, height: u32) -> Option<Pixmap> {
    let mut scaled = Pixmap::new(width, height)?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "picture sizes are far below 2^24"
    )]
    let (sx, sy) = (
        width as f32 / source.width as f32,
        height as f32 / source.height as f32,
    );
    #[expect(
        clippy::cast_precision_loss,
        reason = "picture sizes are far below 2^24"
    )]
    let to_scaled = Transform::from_row(
        sx,
        0.0,
        0.0,
        sy,
        -(source.x as f32) * sx,
        -(source.y as f32) * sy,
    );
    let paint = Paint {
        shader: Pattern::new(
            texture.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Nearest,
            1.0,
            to_scaled,
        ),
        anti_alias: false,
        ..Paint::default()
    };
    scaled.fill_rect(whole(width, height)?, &paint, Transform::identity(), None);
    Some(scaled)
}
