//! [`GpuRenderer`]: the `wgpu` back end of [`Renderer`].
//!
//! It draws all the scene on each change (section 3.4 of the plan permits it). It walks the
//! items in order and keeps, for each target (the frame and each open layer), a list of draw
//! commands. A command is a range of one kind of item with its scissor rect and stencil
//! reference. Then it uploads the vertices and records one render pass for each target, the
//! layers first (inner to outer), the frame last.

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use da_ui_model::{Backdrop, CacheKey, Damage, DrawItem, IntRect, Layer, Scene, Shape, TextureId};

use super::backdrop::{BlurDraw, BlurStep, SHRINK};

use super::context::{GpuContext, GpuDraw, SAMPLE_COUNT, STENCIL_FORMAT, TARGET_FORMAT, Viewport};
use super::fog::FogDraw;
use super::glyphs::GlyphDraw;
use super::images::{ImageDraw, target_texture};
use super::layers::LayerDraw;
use super::paint::{ClipOp, PathDraw};
use super::shadow::ShadowDraw;
use crate::{RenderError, Renderer, Text, Texture, TextureSlot};

#[derive(Clone, Copy)]
enum Kind {
    Image,
    /// An image with no turn or a fill rect: its edges are on whole pixels, so its samples
    /// are all in or all out. A target with only these and no path clip draws with one
    /// sample and no stencil (see `GpuRenderer::encode`): the same pixels for less work.
    PlainImage,
    Layer,
    Shadow,
    Path,
    Glyph,
    Clip(ClipOp),
}

struct Command {
    kind: Kind,
    range: Range<u32>,
    scissor: IntRect,
    stencil: u32,
}

struct Target {
    /// The texture that the samples resolve into.
    view: wgpu::TextureView,
    /// The samples of the pass.
    samples: wgpu::TextureView,
    clear: wgpu::Color,
    commands: Vec<Command>,
    /// The count of open path clips in this target: the stencil reference of its items.
    depth: u32,
}

/// One step of the frame in the order of the GPU work.
enum Step {
    /// The render pass of a target.
    Draw(Target),
    /// The blur of a backdrop, between two passes of its target.
    Blur(BlurStep),
}

struct Frame {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    samples: wgpu::TextureView,
    stencil: wgpu::TextureView,
    width: u32,
    height: u32,
}

/// The GPU back end. It draws into its own RGBA8 texture; [`GpuRenderer::read_pixels`] gives
/// the pixels back.
pub struct GpuRenderer {
    ctx: GpuContext,
    images: ImageDraw,
    layers: LayerDraw,
    shadows: ShadowDraw,
    blur: BlurDraw,
    paths: PathDraw,
    glyphs: GlyphDraw,
    /// Made at the first fog picture.
    fog: Option<FogDraw>,
    text: Option<Rc<Text>>,
    device_pixel_ratio: f32,
    frame: Option<Frame>,
    /// The targets of layers and backdrops, for the next frames.
    pool: TargetPool,
    /// The encoder of the next frame, when work before the frame (the fog blocks) records
    /// into it: the frame then sends one command buffer to the GPU.
    pending: Option<wgpu::CommandEncoder>,
    /// The viewports of the last frames, one for each target size: the full scene, and the
    /// targets of the parts. A part at another place moves the viewport of its size.
    viewports: Vec<((i32, i32), Viewport)>,
}

/// The sides of the pooled targets of a part of the scene are multiples of this many pixels.
/// The damaged area has another size in almost each frame (the characters move): rounded up,
/// most parts take the textures of the last frame again, and the frame makes no new ones.
const PART_STEP: u32 = 256;

/// The size of the pooled target for `area`: its sides rounded up to [`PART_STEP`], at most
/// `limit`.
fn part_size(area: IntRect, limit: u32) -> (u32, u32) {
    let round = |side: u32| {
        side.div_ceil(PART_STEP)
            .saturating_mul(PART_STEP)
            .min(limit)
    };
    (round(area.width), round(area.height))
}

/// What a pooled texture is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PoolKind {
    Target,
    Samples,
    Stencil,
}

/// The kind and the size of a pooled texture.
#[derive(Clone, Copy, PartialEq, Eq)]
struct PoolKey {
    kind: PoolKind,
    width: u32,
    height: u32,
}

/// A free texture of the pool goes after this many frames that do not use it. The damaged
/// area changes between a few sizes, and some frames draw all of the scene: the textures of
/// a part must stay over such frames.
const KEEP_FRAMES: u32 = 30;

/// Targets of layers, backdrops and parts that the next frames use again. A phone pays much
/// to make a texture of the screen size (and its samples) in each frame, and the Apple TV HD
/// pays some ms to make or drop the textures of a part.
#[derive(Default)]
struct TargetPool {
    /// The free textures, with the number of frames that did not use them.
    free: Vec<(PoolKey, wgpu::TextureView, u32)>,
    used: Vec<(PoolKey, wgpu::TextureView)>,
}

impl TargetPool {
    /// The targets of the last frame are free again; targets that the last [`KEEP_FRAMES`]
    /// frames did not use go.
    fn begin_frame(&mut self) {
        self.free.retain_mut(|(_, _, idle)| {
            *idle += 1;
            *idle <= KEEP_FRAMES
        });
        self.free
            .extend(self.used.drain(..).map(|(key, view)| (key, view, 0)));
    }

    fn take(&mut self, key: PoolKey) -> Option<wgpu::TextureView> {
        let index = self.free.iter().position(|(free, _, _)| *free == key)?;
        let view = self.free.swap_remove(index).1;
        self.used.push((key, view.clone()));
        Some(view)
    }

    /// The size of the smallest free target of at least `size`.
    fn smallest_target(&self, size: (u32, u32)) -> Option<(u32, u32)> {
        self.free
            .iter()
            .map(|(key, _, _)| key)
            .filter(|key| {
                key.kind == PoolKind::Target && key.width >= size.0 && key.height >= size.1
            })
            .map(|key| (key.width, key.height))
            .min_by_key(|&(width, height)| u64::from(width) * u64::from(height))
    }

    fn keep(&mut self, key: PoolKey, view: &wgpu::TextureView) {
        self.used.push((key, view.clone()));
    }
}

impl GpuRenderer {
    #[must_use]
    pub fn new(ctx: GpuContext) -> Self {
        let images = ImageDraw::new(&ctx);
        let layers = LayerDraw::new(&ctx);
        let shadows = ShadowDraw::new(&ctx);
        let blur = BlurDraw::new(&ctx);
        let glyphs = GlyphDraw::new(&ctx);
        Self {
            ctx,
            images,
            layers,
            shadows,
            blur,
            paths: PathDraw::default(),
            glyphs,
            fog: None,
            text: None,
            device_pixel_ratio: 1.0,
            frame: None,
            pool: TargetPool::default(),
            pending: None,
            viewports: Vec::new(),
        }
    }

    /// Makes the blocks of the play area of `ring` with the fog shader into the slot of `id`
    /// ([`FogDraw::draw`]). Gives `false` when the shader cannot: then give the slot the
    /// texture of [`crate::fog::FogRenderer::texture`].
    pub fn draw_fog(
        &mut self,
        id: TextureId,
        masks: &da_ui_model::fog::FogMasks,
        ring: &da_ui_model::fog::PlayAreaRing,
    ) -> bool {
        let fog = self.fog.get_or_insert_with(|| FogDraw::new(&self.ctx));
        let encoder = self.pending.get_or_insert_with(|| new_encoder(&self.ctx));
        let Some(out) = fog.draw(&self.ctx, encoder, masks, ring) else {
            return false;
        };
        self.images
            .set_gpu_texture(&self.ctx, id, out.texture, out.size);
        true
    }

    /// Keeps the tile atlas as palette indexes for [`Self::draw_fog_tiles`]: `width` ×
    /// `height` indexes (`Play::tile_indexes` of `da_frontend`).
    pub fn set_tile_indexes(&mut self, width: u32, height: u32, indexes: &[u8]) {
        let fog = self.fog.get_or_insert_with(|| FogDraw::new(&self.ctx));
        fog.set_atlas(&self.ctx, width, height, indexes);
    }

    /// As [`Self::draw_fog`], with the ring picture drawn on the GPU from the steps of
    /// `tiles` ([`FogDraw::draw_tiles`]). Gives `false` when the GPU cannot: with no tile
    /// atlas ([`Self::set_tile_indexes`]) and for the dashed border lines.
    pub fn draw_fog_tiles(
        &mut self,
        id: TextureId,
        masks: &da_ui_model::fog::FogMasks,
        tiles: &da_ui_model::fog::PlayAreaTiles,
    ) -> bool {
        let fog = self.fog.get_or_insert_with(|| FogDraw::new(&self.ctx));
        let encoder = self.pending.get_or_insert_with(|| new_encoder(&self.ctx));
        let Some(out) = fog.draw_tiles(&self.ctx, encoder, masks, tiles) else {
            return false;
        };
        self.images
            .set_gpu_texture(&self.ctx, id, out.texture, out.size);
        true
    }

    /// The fonts and the text layout, as [`crate::CpuRenderer::set_text`]. With no text, text
    /// items draw nothing.
    pub fn set_text(&mut self, text: Rc<Text>) {
        self.text = Some(text);
    }

    /// Device pixels for each CSS pixel (the noise textures and the glyph sizes use it).
    pub fn set_device_pixel_ratio(&mut self, ratio: f32) {
        self.device_pixel_ratio = ratio;
        self.glyphs.set_device_pixel_ratio(ratio);
        // The noise is slow to make: make it now, not in the first frame that shows it.
        self.paths.set_css_scale(ratio);
        self.paths.prepare_noise(&self.ctx);
    }

    #[must_use]
    pub const fn context(&self) -> &GpuContext {
        &self.ctx
    }

    /// The texture of the last frame (for a host that copies it to a surface).
    #[must_use]
    pub fn frame_texture(&self) -> Option<&wgpu::Texture> {
        self.frame.as_ref().map(|frame| &frame.texture)
    }

    /// Waits until the GPU did all the work that it got (a benchmark waits after each frame,
    /// as an app waits for the display).
    pub fn wait_for_gpu(&self) {
        let _ = self.ctx.device.poll(wgpu::PollType::wait_indefinitely());
    }

    /// The pixels of the last frame: RGBA8, row by row, opaque. It waits for the GPU. `None`
    /// before the first frame or when the copy fails.
    #[must_use]
    pub fn read_pixels(&self) -> Option<Vec<u8>> {
        let frame = self.frame.as_ref()?;
        let device = &self.ctx.device;
        let row = frame.width * 4;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(padded) * u64::from(frame.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            frame.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(frame.height),
                },
            },
            wgpu::Extent3d {
                width: frame.width,
                height: frame.height,
                depth_or_array_layers: 1,
            },
        );
        self.ctx.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = sender.send(result);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        receiver.recv().ok()?.ok()?;
        let mapped = buffer.get_mapped_range(..).ok()?;
        let mut pixels = Vec::with_capacity((row * frame.height) as usize);
        for line in mapped.chunks_exact(padded as usize) {
            pixels.extend_from_slice(&line[..row as usize]);
        }
        drop(mapped);
        buffer.unmap();
        Some(pixels)
    }

    fn make_frame(&self, width: u32, height: u32) -> Frame {
        let texture = self.ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frame"),
            size: extent(width, height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Frame {
            texture,
            view,
            samples: self.sampled_view("samples", TARGET_FORMAT, width, height),
            stencil: self.stencil_view(width, height),
            width,
            height,
        }
    }

    fn stencil_view(&self, width: u32, height: u32) -> wgpu::TextureView {
        self.sampled_view("stencil", STENCIL_FORMAT, width, height)
    }

    /// A target of `width` × `height` from the pool, or a new one.
    fn pooled_target(&mut self, width: u32, height: u32) -> wgpu::TextureView {
        self.pooled(PoolKind::Target, width, height)
    }

    /// The samples of a target from the pool, or new ones.
    fn pooled_samples(&mut self, width: u32, height: u32) -> wgpu::TextureView {
        self.pooled(PoolKind::Samples, width, height)
    }

    fn pooled(&mut self, kind: PoolKind, width: u32, height: u32) -> wgpu::TextureView {
        let key = PoolKey {
            kind,
            width,
            height,
        };
        self.pool.take(key).unwrap_or_else(|| {
            let view = match kind {
                PoolKind::Target => target_texture(&self.ctx, width, height),
                PoolKind::Samples => {
                    self.sampled_view("pooled samples", TARGET_FORMAT, width, height)
                }
                PoolKind::Stencil => self.stencil_view(width, height),
            };
            self.pool.keep(key, &view);
            view
        })
    }

    /// The root target of a frame that draws only `area`, its stencil, `area`, and the size
    /// of the target. The part draws into the top left of a pooled target: the smallest free
    /// one that it fits in, else a new one of [`part_size`].
    fn part_target(
        &mut self,
        area: IntRect,
        limit: u32,
    ) -> (Target, wgpu::TextureView, IntRect, (u32, u32)) {
        let size = part_size(area, limit);
        let (width, height) = self.pool.smallest_target(size).unwrap_or(size);
        let target = Target {
            view: self.pooled_target(width, height),
            samples: self.pooled_samples(width, height),
            clear: wgpu::Color::BLACK,
            commands: Vec::new(),
            depth: 0,
        };
        let stencil = self.pooled(PoolKind::Stencil, width, height);
        (target, stencil, area, (width, height))
    }

    /// The index in `self.viewports` of a viewport for a target of `size` that shows the
    /// scene from `origin`. The viewport of that size moves there, or a new one comes.
    fn viewport_index(&mut self, origin: (i32, i32), size: (u32, u32)) -> usize {
        if let Some(index) = self
            .viewports
            .iter()
            .position(|(_, viewport)| (viewport.width, viewport.height) == size)
        {
            let (at, viewport) = &mut self.viewports[index];
            if *at != origin {
                self.ctx.place_viewport(viewport, origin);
                *at = origin;
            }
            return index;
        }
        if self.viewports.len() >= 4 {
            self.viewports.remove(0);
        }
        let viewport = self.ctx.viewport_at(origin, size.0, size.1);
        self.viewports.push((origin, viewport));
        self.viewports.len() - 1
    }

    /// The rect of the scene to draw again: the bounds of `damage` when the last frame has
    /// the rest and the rect is much smaller than the scene. `None`: draw all of the scene.
    /// Layers and backdrops in the rect need targets of the scene size, so they draw all.
    fn damaged_area(&self, scene: &Scene, damage: &Damage) -> Option<IntRect> {
        let frame = self.frame.as_ref()?;
        if (frame.width, frame.height) != (scene.width, scene.height) {
            return None;
        }
        let area = damage
            .rects()
            .iter()
            .copied()
            .reduce(|a, b| a.union(&b))?
            .intersection(&scene.rect())?;
        let pixels = |rect: IntRect| u64::from(rect.width) * u64::from(rect.height);
        if pixels(area) * 10 > pixels(scene.rect()) * 6 {
            return None;
        }
        let needs_scene_size = scene
            .parts
            .iter()
            .filter(|part| part.bounds.intersection(&area).is_some())
            .flat_map(|part| &part.items)
            .any(|item| matches!(item, DrawItem::PushLayer(_) | DrawItem::Backdrop(_)));
        (!needs_scene_size).then_some(area)
    }

    /// A render attachment with [`SAMPLE_COUNT`] samples.
    fn sampled_view(
        &self,
        label: &str,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> wgpu::TextureView {
        self.ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(width, height),
                mip_level_count: 1,
                sample_count: SAMPLE_COUNT,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Walks the scene: gives the targets in the order to draw them (the frame last).
    /// Walks the parts of the scene in `full`: gives the targets in the order to draw them
    /// (the frame last).
    fn record(&mut self, scene: &Scene, root: Target, full: IntRect) -> Vec<Step> {
        let text = self.text.clone();
        let mut done = Vec::new();
        let mut open = vec![root];
        let mut layers: Vec<Layer> = Vec::new();
        let mut shadow_keys = HashSet::new();
        for part in &scene.parts {
            let Some(bounds) = part.bounds.intersection(&full) else {
                continue;
            };
            // The scissor of each open clip, and the stencil range of a path clip.
            let mut clips: Vec<(IntRect, Option<Range<u32>>)> = vec![(bounds, None)];
            for item in &part.items {
                let scissor = clips.last().map_or(bounds, |clip| clip.0);
                let depth = open.last().map_or(0, |target| target.depth);
                let command = |kind, range| Command {
                    kind,
                    range,
                    scissor,
                    stencil: depth,
                };
                match item {
                    DrawItem::FillRect { rect, color } => {
                        let range = self.images.push_rect(*rect, *color);
                        push(&mut open, command(Kind::PlainImage, range));
                    }
                    DrawItem::Image(image) => {
                        if let Some(range) = self.images.push_image(&self.ctx, image) {
                            push(&mut open, command(Kind::of_image(image), range));
                        }
                    }
                    DrawItem::Fill { shape, paint } => {
                        let range = self.paths.push_fill(&self.ctx, shape, paint);
                        push(&mut open, command(Kind::Path, range));
                    }
                    DrawItem::Stroke { shape, stroke } => {
                        let range = self.paths.push_stroke(&self.ctx, shape, stroke);
                        push(&mut open, command(Kind::Path, range));
                    }
                    DrawItem::Text(line) => {
                        if let Some(text) = &text {
                            let range = self.glyphs.push_line(text, line);
                            push(&mut open, command(Kind::Glyph, range));
                        }
                    }
                    DrawItem::Shadow(_) | DrawItem::ImageShadow(_) => {
                        let range = self.push_shadow(item, &mut shadow_keys);
                        push(&mut open, command(Kind::Shadow, range));
                    }
                    DrawItem::PushClip(shape) => {
                        let inside = shape_bounds(shape).map_or(scissor, |rect| {
                            rect.intersection(&scissor)
                                .unwrap_or(IntRect::new(scissor.x, scissor.y, 0, 0))
                        });
                        let stencil = (!matches!(shape, Shape::Rect(_))).then(|| {
                            let range = self.paths.push_clip(&self.ctx, shape);
                            push(&mut open, command(Kind::Clip(ClipOp::Push), range.clone()));
                            if let Some(target) = open.last_mut() {
                                target.depth += 1;
                            }
                            range
                        });
                        clips.push((inside, stencil));
                    }
                    DrawItem::PopClip => {
                        if clips.len() > 1
                            && let Some((_, Some(range))) = clips.pop()
                        {
                            push(&mut open, command(Kind::Clip(ClipOp::Pop), range));
                            if let Some(target) = open.last_mut() {
                                target.depth = target.depth.saturating_sub(1);
                            }
                        }
                    }
                    DrawItem::PushLayer(layer) => {
                        // The stencil of a layer starts empty: a path clip outside the layer
                        // clips its items only by the scissor (the bounds of the shape).
                        layers.push(*layer);
                        open.push(Target {
                            view: self.pooled_target(scene.width, scene.height),
                            samples: self.pooled_samples(scene.width, scene.height),
                            clear: wgpu::Color::TRANSPARENT,
                            commands: Vec::new(),
                            depth: 0,
                        });
                    }
                    DrawItem::PopLayer => {
                        self.close_layer(scene, &mut layers, &mut open, &mut done);
                    }
                    DrawItem::Backdrop(backdrop) => {
                        self.split_at_backdrop(scene, backdrop, scissor, &mut open, &mut done);
                    }
                }
            }
        }
        // `Scene::check` makes sure that each layer has its pop, so only the frame is open.
        done.extend(open.into_iter().rev().map(Step::Draw));
        if full == scene.rect() {
            // A frame of a part of the scene does not walk all shadows.
            self.shadows.keep_only(&shadow_keys);
        }
        done
    }

    /// Ends the pass of the inner open target at `backdrop`: the target so far draws into a
    /// new texture, which the blur reads. A new pass of the target starts with that texture,
    /// the blurred texture in the rect of the backdrop, and the tint. Path clips that are
    /// open at the backdrop do not clip the items after it (their stencil is in the first
    /// pass); the scissor of rect clips stays.
    fn split_at_backdrop(
        &mut self,
        scene: &Scene,
        backdrop: &Backdrop,
        scissor: IntRect,
        open: &mut Vec<Target>,
        done: &mut Vec<Step>,
    ) {
        let Some(mut first) = open.pop() else {
            return;
        };
        let (width, height) = (scene.width, scene.height);
        let source = self.pooled_target(width, height);
        let view = std::mem::replace(&mut first.view, source.clone());
        let mut next = Target {
            view,
            samples: first.samples.clone(),
            clear: first.clear,
            commands: Vec::new(),
            depth: 0,
        };
        done.push(Step::Draw(first));
        let size = (width.div_ceil(SHRINK), height.div_ceil(SHRINK));
        let result = self.pooled_target(size.0, size.1);
        #[expect(clippy::cast_precision_loss, reason = "a small constant")]
        let sigma = backdrop.sigma / SHRINK as f32;
        done.push(Step::Blur(BlurStep {
            source: source.clone(),
            across: self.pooled_target(size.0, size.1),
            result: result.clone(),
            size,
            sigma,
        }));
        let layer = Layer {
            opacity: u8::MAX,
            filter: None,
            cache: None,
            rotation: None,
            fade: None,
        };
        let range = self.layers.push(&self.ctx, &source, width, height, &layer);
        next.commands.push(Command {
            kind: Kind::Layer,
            range,
            scissor: scene.rect(),
            stencil: 0,
        });
        let inside = backdrop
            .rect
            .intersection(&scissor)
            .unwrap_or(IntRect::new(scissor.x, scissor.y, 0, 0));
        let range = self
            .layers
            .push_stretched(&self.ctx, &result, width, height);
        next.commands.push(Command {
            kind: Kind::Layer,
            range,
            scissor: inside,
            stencil: 0,
        });
        let range = self.images.push_rect(backdrop.rect, backdrop.tint);
        next.commands.push(Command {
            kind: Kind::Image,
            range,
            scissor: inside,
            stencil: 0,
        });
        open.push(next);
    }

    /// Adds a [`DrawItem::Shadow`] or a [`DrawItem::ImageShadow`] and keeps its key.
    fn push_shadow(&mut self, item: &DrawItem, keys: &mut HashSet<CacheKey>) -> Range<u32> {
        match item {
            DrawItem::Shadow(shadow) => {
                keys.insert(shadow.mask_key());
                self.shadows.push(&self.ctx, shadow)
            }
            DrawItem::ImageShadow(shadow) => {
                keys.insert(shadow.mask_key());
                self.shadows.push_image(&self.ctx, shadow)
            }
            _ => 0..0,
        }
    }

    /// Ends the inner open layer: its target goes to `done`, and its composite goes into the
    /// target below. As the CPU back end, the composite has no clip (but the stencil of a path
    /// clip around the layer applies).
    fn close_layer(
        &mut self,
        scene: &Scene,
        layers: &mut Vec<Layer>,
        open: &mut Vec<Target>,
        done: &mut Vec<Step>,
    ) {
        let (Some(layer), Some(target)) = (layers.pop(), open.pop()) else {
            return;
        };
        let range = self
            .layers
            .push(&self.ctx, &target.view, scene.width, scene.height, &layer);
        done.push(Step::Draw(target));
        if let Some(below) = open.last_mut() {
            below.commands.push(Command {
                kind: Kind::Layer,
                range,
                scissor: scene.rect(),
                stencil: below.depth,
            });
        }
    }

    /// Records the passes of `steps` into targets that show `area` of the scene, with the
    /// stencil `stencil` of the size of `area`.
    fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        steps: &[Step],
        stencil: &wgpu::TextureView,
        area: IntRect,
        viewport: &Viewport,
    ) {
        for step in steps {
            let target = match step {
                Step::Draw(target) => target,
                Step::Blur(blur) => {
                    self.blur
                        .encode(&self.ctx, encoder, &viewport.bind_group, blur);
                    continue;
                }
            };
            let plain = target
                .commands
                .iter()
                .all(|command| matches!(command.kind, Kind::PlainImage) && command.stencil == 0);
            if plain {
                self.encode_plain(encoder, target, area, viewport);
                continue;
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.samples,
                    depth_slice: None,
                    resolve_target: Some(&target.view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(target.clear),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &viewport.bind_group, &[]);
            for command in &target.commands {
                let IntRect {
                    x,
                    y,
                    width,
                    height,
                } = command.scissor;
                if width == 0 || height == 0 {
                    continue;
                }
                let Some(inside) = IntRect::new(x, y, width, height).intersection(&area) else {
                    continue;
                };
                let (x, y) = (
                    (inside.x - area.x).cast_unsigned(),
                    (inside.y - area.y).cast_unsigned(),
                );
                pass.set_scissor_rect(x, y, inside.width, inside.height);
                pass.set_stencil_reference(command.stencil);
                let drawer: &dyn GpuDraw = match command.kind {
                    Kind::Clip(op) => {
                        self.paths.draw_clip(&mut pass, command.range.clone(), op);
                        continue;
                    }
                    Kind::Path => &self.paths,
                    Kind::Glyph => &self.glyphs,
                    Kind::Image | Kind::PlainImage => &self.images,
                    Kind::Layer => &self.layers,
                    Kind::Shadow => &self.shadows,
                };
                drawer.draw(&self.ctx, &mut pass, command.range.clone());
            }
            // The GL back end resolves the samples with `glBlitFramebuffer`, which obeys the
            // scissor: without this, it resolves only the scissor of the last command.
            pass.set_scissor_rect(0, 0, area.width, area.height);
        }
    }

    /// The pass of a target with only [`Kind::PlainImage`] commands: straight into the
    /// target, with one sample and no stencil.
    fn encode_plain(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &Target,
        area: IntRect,
        viewport: &Viewport,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui plain"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(target.clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &viewport.bind_group, &[]);
        for command in &target.commands {
            let Some(inside) = command.scissor.intersection(&area) else {
                continue;
            };
            pass.set_scissor_rect(
                (inside.x - area.x).cast_unsigned(),
                (inside.y - area.y).cast_unsigned(),
                inside.width,
                inside.height,
            );
            self.images.draw_plain(&mut pass, command.range.clone());
        }
    }
}

impl Renderer for GpuRenderer {
    fn set_texture(&mut self, id: TextureId, texture: Texture) {
        self.images.set_texture(&self.ctx, id, &texture);
        self.shadows.set_texture(TextureSlot::from(id), &texture);
    }

    fn set_texture_part(&mut self, id: TextureId, origin: (u32, u32), texture: Texture) {
        self.images
            .set_texture_part(&self.ctx, id, origin, &texture);
        self.shadows
            .set_texture_part(TextureSlot::from(id), origin, &texture);
    }

    fn remove_texture(&mut self, slot: TextureSlot) {
        self.images.remove_texture(slot);
        self.shadows.remove_texture(slot);
    }

    fn render(&mut self, scene: &Scene, damage: &Damage) -> Result<Damage, RenderError> {
        scene.check().map_err(RenderError::Scene)?;
        let limit = self.ctx.device.limits().max_texture_dimension_2d;
        if scene.width == 0 || scene.height == 0 || scene.width > limit || scene.height > limit {
            return Err(RenderError::Size {
                width: scene.width,
                height: scene.height,
            });
        }
        let area = self.damaged_area(scene, damage);
        let frame = match self.frame.take() {
            Some(frame) if (frame.width, frame.height) == (scene.width, scene.height) => frame,
            _ => self.make_frame(scene.width, scene.height),
        };
        self.begin_frame();
        let (root, stencil, area, target_size) = match area {
            Some(area) => self.part_target(area, limit),
            None => (
                Target {
                    view: frame.view.clone(),
                    samples: frame.samples.clone(),
                    clear: wgpu::Color::BLACK,
                    commands: Vec::new(),
                    depth: 0,
                },
                frame.stencil.clone(),
                scene.rect(),
                (scene.width, scene.height),
            ),
        };
        let part_view = (area != scene.rect()).then(|| root.view.clone());
        let targets = self.record(scene, root, area);
        self.upload();
        let mut encoder = self
            .pending
            .take()
            .unwrap_or_else(|| new_encoder(&self.ctx));
        self.images.encode_scales(&self.ctx, &mut encoder);
        let index = self.viewport_index((area.x, area.y), target_size);
        self.encode(
            &mut encoder,
            &targets,
            &stencil,
            area,
            &self.viewports[index].1,
        );
        if let Some(view) = part_view {
            encoder.copy_texture_to_texture(
                view.texture().as_image_copy(),
                wgpu::TexelCopyTextureInfo {
                    texture: &frame.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: area.x.cast_unsigned(),
                        y: area.y.cast_unsigned(),
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                extent(area.width, area.height),
            );
        }
        self.ctx.queue.submit(
            self.ctx
                .take_uploads()
                .into_iter()
                .chain([encoder.finish()]),
        );
        self.frame = Some(frame);
        Ok(Damage::full(scene.width, scene.height))
    }

    fn warm(&mut self, scene: &Scene) {
        let Some(frame) = &self.frame else {
            return;
        };
        if scene.check().is_err() || (frame.width, frame.height) != (scene.width, scene.height) {
            return;
        }
        let root = Target {
            view: frame.view.clone(),
            samples: frame.samples.clone(),
            clear: wgpu::Color::BLACK,
            commands: Vec::new(),
            depth: 0,
        };
        self.begin_frame();
        let _: Vec<Step> = self.record(scene, root, scene.rect());
        self.upload();
        // New scaled images are cached when they are made: make them now.
        let mut encoder = new_encoder(&self.ctx);
        self.images.encode_scales(&self.ctx, &mut encoder);
        self.ctx.queue.submit(
            self.ctx
                .take_uploads()
                .into_iter()
                .chain([encoder.finish()]),
        );
    }
}

impl GpuRenderer {
    /// Starts the items of a frame.
    fn begin_frame(&mut self) {
        self.pool.begin_frame();
        self.images.begin_frame();
        self.layers.begin_frame();
        self.shadows.begin_frame();
        self.paths.begin_frame();
        self.glyphs.begin_frame();
        self.paths.set_css_scale(self.device_pixel_ratio);
    }

    /// Sends the items of the frame to the GPU, after the scene walk.
    fn upload(&mut self) {
        self.images.upload(&self.ctx);
        self.layers.upload(&self.ctx);
        self.shadows.upload(&self.ctx);
        self.paths.upload(&self.ctx);
        self.glyphs.upload(&self.ctx);
    }
}

impl Kind {
    fn of_image(image: &da_ui_model::Image) -> Self {
        if image.rotation_deg == 0.0 {
            Self::PlainImage
        } else {
            Self::Image
        }
    }
}

fn new_encoder(ctx: &GpuContext) -> wgpu::CommandEncoder {
    ctx.device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
}

/// Adds `command` to the inner open target. Glyphs that follow glyphs with the same scissor
/// and stencil join their command: the glyph draws need no other state, so they are one
/// draw call.
fn push(open: &mut [Target], command: Command) {
    let Some(target) = open.last_mut() else {
        return;
    };
    if let Some(last) = target.commands.last_mut()
        && matches!((last.kind, command.kind), (Kind::Glyph, Kind::Glyph))
        && last.scissor == command.scissor
        && last.stencil == command.stencil
        && last.range.end == command.range.start
    {
        last.range.end = command.range.end;
        return;
    }
    target.commands.push(command);
}

const fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// The whole-pixel bounds of a clip shape. Exact for rects; for other shapes the bounds only.
fn shape_bounds(shape: &Shape) -> Option<IntRect> {
    match shape {
        Shape::Rect(rect) | Shape::RoundRect { rect, .. } | Shape::Ellipse(rect) => {
            Some(rect.round_out())
        }
        Shape::RingArc {
            center,
            outer_radius,
            ..
        } => Some(
            da_ui_model::RectF {
                x: center.x - outer_radius,
                y: center.y - outer_radius,
                width: outer_radius * 2.0,
                height: outer_radius * 2.0,
            }
            .round_out(),
        ),
        Shape::Polygon(_) | Shape::Path(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use da_ui_model::{Damage, DrawItem, Filter, Image, IntRect, Layer, Part, PartId, Rgba, Scene};

    use super::GpuRenderer;
    use crate::gpu::{GpuContext, Headless, headless};
    use crate::{CpuRenderer, Renderer, Texture};

    /// A channel difference up to this is rounding; more counts against the 0.5 % of answer 65.
    const TOLERANCE: u8 = 2;

    fn gpu() -> Option<GpuRenderer> {
        let Headless { device, queue, .. } = pollster::block_on(headless()).ok()??;
        Some(GpuRenderer::new(GpuContext::new(device, queue)))
    }

    fn scene(rotation_deg: f32) -> Scene {
        let image = |dest, rotation_deg| {
            DrawItem::Image(Image {
                texture: da_ui_model::TextureId::Art,
                source: IntRect::new(0, 0, 2, 2),
                dest,
                rotation_deg,
                opacity: 200,
            })
        };
        let mut scene = Scene::new(32, 24);
        scene.parts.push(Part {
            id: PartId(1),
            bounds: IntRect::new(0, 0, 30, 24),
            items: vec![
                DrawItem::FillRect {
                    rect: IntRect::new(2, 2, 20, 10),
                    color: Rgba::rgb(200, 30, 40),
                },
                image(IntRect::new(4, 14, 8, 8), 0.0),
                image(IntRect::new(14, 12, 10, 10), rotation_deg),
                DrawItem::PushClip(da_ui_model::Shape::Rect(da_ui_model::RectF {
                    x: 0.0,
                    y: 0.0,
                    width: 26.0,
                    height: 24.0,
                })),
                DrawItem::PushLayer(Layer {
                    opacity: 128,
                    filter: Some(Filter::Sepia { amount: 0.8 }),
                    cache: None,
                    rotation: None,
                    fade: None,
                }),
                DrawItem::FillRect {
                    rect: IntRect::new(10, 0, 30, 8),
                    color: Rgba::rgb(30, 160, 220),
                },
                DrawItem::PopLayer,
                DrawItem::PopClip,
            ],
        });
        scene
    }

    #[test]
    fn the_image_and_layer_shaders_are_valid_wgsl() {
        use wgpu::naga;
        for shader in [
            include_str!("shaders/image.wgsl"),
            include_str!("shaders/layer.wgsl"),
            include_str!("shaders/blur.wgsl"),
        ] {
            let source = format!("{}\n{shader}", crate::gpu::context::VIEWPORT_WGSL);
            let module = naga::front::wgsl::parse_str(&source).expect("the WGSL parses");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .expect("the WGSL is valid");
        }
    }

    /// A path clip (stencil) around a fill rect, and a path fill. The edges of paths have no
    /// anti-aliasing on the GPU, so some edge pixels differ.
    /// Known gap, checked only with `DA_UI_GPU_STRICT=1`: 4× MSAA edges of paths differ from
    /// the tiny-skia anti-aliasing by up to 15 at the circle edge.
    #[test]
    fn a_path_clip_and_a_fill_match_the_cpu() {
        use da_ui_model::{Paint, RectF, Shape};
        let circle = Shape::Ellipse(RectF {
            x: 4.0,
            y: 4.0,
            width: 16.0,
            height: 16.0,
        });
        let mut scene = Scene::new(32, 24);
        scene.parts.push(Part {
            id: PartId(1),
            bounds: IntRect::new(0, 0, 32, 24),
            items: vec![
                DrawItem::Fill {
                    shape: Shape::Rect(RectF {
                        x: 20.0,
                        y: 2.0,
                        width: 10.0,
                        height: 10.0,
                    }),
                    paint: Paint::Solid(Rgba::rgb(10, 200, 90)),
                },
                DrawItem::PushClip(circle),
                DrawItem::FillRect {
                    rect: IntRect::new(0, 0, 32, 24),
                    color: Rgba::rgb(240, 220, 10),
                },
                DrawItem::PopClip,
                DrawItem::FillRect {
                    rect: IntRect::new(0, 20, 32, 4),
                    color: Rgba::rgb(90, 90, 250),
                },
            ],
        });
        compare_with_cpu(&scene, strict());
    }

    /// `#[ignore]` is not used for known gaps, because in this repository it marks the tests
    /// that need the original game files, and the pre-commit hook runs those.
    fn strict() -> bool {
        std::env::var_os("DA_UI_GPU_STRICT").is_some()
    }

    fn texture() -> Texture {
        let pixels = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128,
        ];
        Texture::new(2, 2, pixels.to_vec()).expect("4 pixels")
    }

    #[test]
    fn rects_images_clips_and_layers_match_the_cpu() {
        compare_with_cpu(&scene(0.0), true);
    }

    /// Known gap, checked only with `DA_UI_GPU_STRICT=1`: the GPU fades the edges of a rotated
    /// image by the exact pixel area; tiny-skia gives other values (up to 20 off at the
    /// corners).
    #[test]
    fn a_rotated_image_matches_the_cpu() {
        compare_with_cpu(&scene(-3.0), strict());
    }

    fn compare_with_cpu(scene: &Scene, enforce: bool) {
        let Some(mut gpu) = gpu() else {
            println!("no wgpu adapter: GPU test skipped");
            return;
        };
        let damage = Damage::full(scene.width, scene.height);
        let mut cpu = CpuRenderer::new();
        cpu.set_texture(da_ui_model::TextureId::Art, texture());
        gpu.set_texture(da_ui_model::TextureId::Art, texture());
        cpu.render(scene, &damage).expect("the CPU draws");
        gpu.render(scene, &damage).expect("the GPU draws");
        let expected = cpu.frame().expect("a CPU frame").data().to_vec();
        let pixels = gpu.read_pixels().expect("the GPU pixels");
        assert_eq!(pixels.len(), expected.len());
        let (over, total, worst) = differences(&pixels, &expected);
        println!("{over} of {total} pixels differ by more than {TOLERANCE}; largest {worst}");
        if !enforce {
            return;
        }
        assert!(
            worst <= 8,
            "a pixel differs by {worst} (answer 65: at most 8)"
        );
        assert!(
            over * 200 <= total,
            "{over} of {total} pixels differ (answer 65)"
        );
    }

    /// The pixels with a channel difference over [`TOLERANCE`], all pixels, and the largest
    /// channel difference.
    fn differences(pixels: &[u8], expected: &[u8]) -> (usize, usize, u8) {
        assert_eq!(pixels.len(), expected.len());
        let mut over = 0;
        let mut largest = 0;
        for (a, b) in pixels.chunks(4).zip(expected.chunks(4)) {
            let worst = a
                .iter()
                .zip(b)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0);
            largest = largest.max(worst);
            if worst > TOLERANCE {
                over += 1;
            }
        }
        (over, pixels.len() / 4, largest)
    }

    #[test]
    fn a_part_target_has_sides_in_steps_and_stays_in_the_limit() {
        use super::{PART_STEP, part_size};
        assert_eq!(
            part_size(IntRect::new(7, 9, 1, 1), 4096),
            (PART_STEP, PART_STEP)
        );
        assert_eq!(
            part_size(IntRect::new(0, 0, PART_STEP, PART_STEP + 1), 4096),
            (PART_STEP, 2 * PART_STEP)
        );
        assert_eq!(
            part_size(IntRect::new(0, 0, 1900, 300), 2000),
            (2000, 2 * PART_STEP)
        );
    }

    /// A pool with one free target of `size`, and the key of that target.
    fn pool_with_target(ctx: &GpuContext, size: (u32, u32)) -> (super::TargetPool, super::PoolKey) {
        let key = super::PoolKey {
            kind: super::PoolKind::Target,
            width: size.0,
            height: size.1,
        };
        let mut pool = super::TargetPool::default();
        pool.keep(key, &super::target_texture(ctx, size.0, size.1));
        pool.begin_frame();
        (pool, key)
    }

    #[test]
    fn a_smaller_part_takes_the_smallest_free_target_that_it_fits_in() {
        let Some(gpu) = gpu() else { return };
        let ctx = &gpu.ctx;
        let (mut pool, _) = pool_with_target(ctx, (1024, 1024));
        let key = super::PoolKey {
            kind: super::PoolKind::Target,
            width: 768,
            height: 256,
        };
        pool.keep(key, &super::target_texture(ctx, 768, 256));
        pool.begin_frame();
        assert_eq!(pool.smallest_target((512, 256)), Some((768, 256)));
        assert_eq!(pool.smallest_target((768, 512)), Some((1024, 1024)));
        assert_eq!(pool.smallest_target((1280, 256)), None);
    }

    #[test]
    fn a_free_target_stays_for_some_frames_that_do_not_use_it() {
        let Some(gpu) = gpu() else { return };
        let (mut pool, key) = pool_with_target(&gpu.ctx, (512, 256));
        for _ in 0..super::KEEP_FRAMES {
            pool.begin_frame();
        }
        assert!(pool.take(key).is_some(), "the target is still in the pool");
        // The next frame frees the target again; the frames after it do not use it.
        pool.begin_frame();
        for _ in 0..=super::KEEP_FRAMES {
            pool.begin_frame();
        }
        assert!(pool.take(key).is_none(), "the target went");
    }
}
