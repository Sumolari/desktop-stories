//! Text of the GPU back end: the glyph atlas and the text pipeline.
//!
//! The glyph images come from [`Text::glyph_image`], the same images that the CPU back end
//! blends (`src/text/glyphs.rs`). The atlas is one RGBA texture: an alpha glyph keeps its
//! coverage in the alpha channel, a color glyph keeps its straight RGBA. One texture keeps the
//! draw order of alpha and color glyphs. The shader reads texels with `textureLoad`, and each
//! quad is on whole device pixels, so a texel goes to one pixel with no filter and the atlas
//! needs no padding between glyphs.
//!
//! [`GlyphDraw`] has the plug-in shape of [`GpuDraw`]: [`GlyphDraw::push_line`] for each
//! `DrawItem::Text`. The atlas positions are known only in `upload`, so a full atlas can grow
//! or repack before any vertex is made. The bands of the spans are solid quads in the same
//! pipeline, so they keep their order with the glyphs.

use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use da_ui_model::{RectF, Rgba, TextLine};
use rustc_hash::FxHashMap as HashMap;

use super::context::{GpuContext, GpuDraw};
use crate::text::{GlyphImage, GlyphKey, GlyphPixels, Text};

/// The side of a new atlas, in texels: the journal and the HUD at 1080p need more than 512,
/// and each growth writes all glyphs again.
const FIRST_SIDE: u32 = 1024;
/// The largest atlas side that we ask for (the device limit can make it smaller).
const MAX_SIDE: u32 = 4096;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A place in the atlas, in texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug)]
struct Shelf {
    y: u32,
    height: u32,
    /// The first free x.
    x: u32,
}

/// A shelf packer: rows ("shelves") of glyphs, filled from left to right.
#[derive(Clone, Debug)]
pub struct ShelfPacker {
    side: u32,
    shelves: Vec<Shelf>,
    /// The first y below the last shelf.
    bottom: u32,
}

impl ShelfPacker {
    #[must_use]
    pub fn new(side: u32) -> Self {
        Self {
            side,
            shelves: Vec::new(),
            bottom: 0,
        }
    }

    #[must_use]
    pub fn side(&self) -> u32 {
        self.side
    }

    /// Finds a free place for a `width` × `height` image. `None`: no place.
    pub fn allocate(&mut self, width: u32, height: u32) -> Option<Slot> {
        if width == 0 || height == 0 || width > self.side || height > self.side {
            return None;
        }
        // The least high shelf that is high enough and has space, but not more than 1.5 times
        // too high (a small glyph in a high shelf loses much space).
        let side = self.side;
        let best = self
            .shelves
            .iter()
            .enumerate()
            .filter(|(_, shelf)| {
                shelf.height >= height
                    && shelf.height <= height + height / 2 + 1
                    && side - shelf.x >= width
            })
            .min_by_key(|(_, shelf)| shelf.height)
            .map(|(index, _)| index);
        let index = if let Some(index) = best {
            index
        } else {
            if side - self.bottom < height {
                return None;
            }
            self.shelves.push(Shelf {
                y: self.bottom,
                height,
                x: 0,
            });
            self.bottom += height;
            self.shelves.len() - 1
        };
        let row = &mut self.shelves[index];
        let slot = Slot {
            x: row.x,
            y: row.y,
            width,
            height,
        };
        row.x += width;
        Some(slot)
    }

    pub fn clear(&mut self) {
        self.shelves.clear();
        self.bottom = 0;
    }
}

/// What [`AtlasLayout::place`] changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placed<K> {
    /// Only these keys are new; the old slots did not move.
    Added(Vec<K>),
    /// All slots changed (the atlas grew or was cleared): upload all entries again.
    Rebuilt,
}

/// The atlas on the CPU side: which key is in which slot. It knows no GPU, so unit tests
/// can use it.
#[derive(Clone, Debug)]
pub struct AtlasLayout<K> {
    packer: ShelfPacker,
    max_side: u32,
    slots: HashMap<K, Slot>,
}

impl<K: Copy + Eq + Hash> AtlasLayout<K> {
    #[must_use]
    pub fn new(first_side: u32, max_side: u32) -> Self {
        let max_side = max_side.max(1);
        Self {
            packer: ShelfPacker::new(first_side.clamp(1, max_side)),
            max_side,
            slots: HashMap::default(),
        }
    }

    #[must_use]
    pub fn side(&self) -> u32 {
        self.packer.side()
    }

    #[must_use]
    pub fn slot(&self, key: K) -> Option<Slot> {
        self.slots.get(&key).copied()
    }

    pub fn slots(&self) -> impl Iterator<Item = (K, Slot)> + '_ {
        self.slots.iter().map(|(key, slot)| (*key, *slot))
    }

    /// Removes all slots and keeps the size.
    pub fn clear(&mut self) {
        self.packer.clear();
        self.slots.clear();
    }

    /// Puts all keys of `frame` (key, width, height) into the atlas. If the atlas is full,
    /// it doubles its side (up to the maximum) and packs all old and new keys again. At the
    /// maximum side, it removes the keys that are not in `frame`. A key that does not fit
    /// even then gets no slot.
    pub fn place(&mut self, frame: &[(K, u32, u32)]) -> Placed<K> {
        let mut added = Vec::new();
        for &(key, width, height) in frame {
            if self.slots.contains_key(&key) {
                continue;
            }
            if let Some(slot) = self.packer.allocate(width, height) {
                self.slots.insert(key, slot);
                added.push(key);
            } else {
                self.rebuild(frame);
                return Placed::Rebuilt;
            }
        }
        Placed::Added(added)
    }

    fn rebuild(&mut self, frame: &[(K, u32, u32)]) {
        let mut all: HashMap<K, (u32, u32)> = self
            .slots
            .iter()
            .map(|(key, slot)| (*key, (slot.width, slot.height)))
            .collect();
        for &(key, width, height) in frame {
            all.insert(key, (width, height));
        }
        let mut side = self.packer.side();
        while side < self.max_side {
            side = side.saturating_mul(2).min(self.max_side);
            if self.pack(side, all.iter().map(|(key, size)| (*key, *size))) {
                return;
            }
        }
        let used: HashMap<K, (u32, u32)> = frame
            .iter()
            .map(|&(key, width, height)| (key, (width, height)))
            .collect();
        self.pack(self.max_side, used.into_iter());
    }

    /// Packs `entries` into a new packer with `side`, the highest first. Returns whether all
    /// fit; the entries that fit keep their slot.
    fn pack(&mut self, side: u32, entries: impl Iterator<Item = (K, (u32, u32))>) -> bool {
        let mut entries: Vec<(K, (u32, u32))> = entries.collect();
        entries.sort_by_key(|&(_, (width, height))| (std::cmp::Reverse(height), width));
        self.packer = ShelfPacker::new(side);
        self.slots.clear();
        let mut all = true;
        for (key, (width, height)) in entries {
            match self.packer.allocate(width, height) {
                Some(slot) => {
                    self.slots.insert(key, slot);
                }
                None => all = false,
            }
        }
        all
    }
}

/// The new `slots` that are side by side in a shelf, with the area of each such row: one
/// copy for a row in place of one for each glyph. On the Apple TV HD the 65 glyphs of a
/// lifted control in a new size took up to 25 ms of GPU time, one copy each.
fn rows<K: Copy>(slots: impl Iterator<Item = (K, Slot)>) -> Vec<(Slot, Vec<(K, Slot)>)> {
    let mut slots: Vec<(K, Slot)> = slots.collect();
    slots.sort_by_key(|(_, slot)| (slot.y, slot.x));
    let mut rows: Vec<(Slot, Vec<(K, Slot)>)> = Vec::new();
    for (key, slot) in slots {
        match rows.last_mut() {
            Some((area, glyphs)) if area.y == slot.y && area.x + area.width == slot.x => {
                area.width += slot.width;
                area.height = area.height.max(slot.height);
                glyphs.push((key, slot));
            }
            _ => rows.push((slot, vec![(key, slot)])),
        }
    }
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Alpha = 0,
    Color = 1,
    Solid = 2,
}

/// One quad of a frame, before the atlas places its glyph.
#[derive(Clone, Debug)]
enum Quad {
    Band {
        rect: RectF,
        color: Rgba,
    },
    Glyph {
        key: GlyphKey,
        image: Arc<GlyphImage>,
        /// The top left device pixel.
        x: i32,
        y: i32,
        color: Rgba,
    },
}

const VERTEX_SIZE: usize = 24;
const VERTICES_PER_QUAD: u32 = 6;

/// The glyph atlas texture and the pipeline that draws `DrawItem::Text`.
pub struct GlyphDraw {
    pipeline: wgpu::RenderPipeline,
    layout: AtlasLayout<GlyphKey>,
    images: HashMap<GlyphKey, Arc<GlyphImage>>,
    texture: Option<(wgpu::Texture, wgpu::BindGroup)>,
    quads: Vec<Quad>,
    vertices: Option<wgpu::Buffer>,
    device_pixel_ratio: f32,
}

impl GlyphDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let shader = ctx.shader("glyph", include_str!("shaders/glyph.wgsl"));
        let attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 8,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Unorm8x4,
                offset: 16,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32,
                offset: 20,
                shader_location: 3,
            },
        ];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: VERTEX_SIZE as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let pipeline = ctx.pipeline("glyph", &shader, &buffers, &[&ctx.texture_layout]);
        let max_side = ctx.device.limits().max_texture_dimension_2d.min(MAX_SIDE);
        Self {
            pipeline,
            layout: AtlasLayout::new(FIRST_SIDE, max_side),
            images: HashMap::default(),
            texture: None,
            quads: Vec::new(),
            vertices: None,
            device_pixel_ratio: 1.0,
        }
    }

    /// Tells the device pixel ratio. When it changes, the atlas is cleared (call
    /// [`Text::set_device_pixel_ratio`] too).
    pub fn set_device_pixel_ratio(&mut self, ratio: f32) {
        if self.device_pixel_ratio.to_bits() != ratio.to_bits() {
            self.device_pixel_ratio = ratio;
            self.clear_atlas();
        }
    }

    /// Removes all glyphs from the atlas (for example after [`Text::clear_caches`]).
    pub fn clear_atlas(&mut self) {
        self.layout.clear();
        self.images.clear();
    }

    /// Adds the bands and glyphs of `line` (in device pixels of the target, moved by the
    /// target origin as for the CPU back end) and returns the range to give to
    /// [`GpuDraw::draw`].
    pub fn push_line(&mut self, text: &Text, line: &TextLine) -> Range<u32> {
        let first = self.vertex_count();
        let layout = text.layout_line(line);
        for band in layout.bands {
            self.quads.push(Quad::Band {
                rect: band.rect,
                color: band.color,
            });
        }
        for glyph in layout.glyphs {
            let Some(image) = text.glyph_image(glyph.key) else {
                continue;
            };
            // The same top left pixel as `text::glyphs::blend`.
            let x = glyph.x.saturating_add(image.left);
            let y = glyph.y.saturating_sub(image.top);
            self.quads.push(Quad::Glyph {
                key: glyph.key,
                image,
                x,
                y,
                color: glyph.color,
            });
        }
        first..self.vertex_count()
    }

    fn vertex_count(&self) -> u32 {
        u32::try_from(self.quads.len())
            .unwrap_or(u32::MAX / VERTICES_PER_QUAD)
            .saturating_mul(VERTICES_PER_QUAD)
    }

    fn make_texture(&mut self, ctx: &GpuContext, side: u32) {
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph atlas"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = ctx.texture_bind_group(&view, &ctx.nearest);
        self.texture = Some((texture, bind_group));
    }

    /// Writes all glyphs of the layout in one write of the whole atlas: one copy in place of
    /// one copy per glyph (thousands after a growth).
    fn write_all(&self, ctx: &GpuContext) {
        let side = self.layout.side();
        let atlas = Slot {
            x: 0,
            y: 0,
            width: side,
            height: side,
        };
        self.write(ctx, atlas, self.layout.slots());
    }

    /// Writes the pixels of `area` of the atlas, with the images of `glyphs` in it.
    fn write(
        &self,
        ctx: &GpuContext,
        area: Slot,
        glyphs: impl IntoIterator<Item = (GlyphKey, Slot)>,
    ) {
        let Some((texture, _)) = &self.texture else {
            return;
        };
        let stride = area.width as usize * 4;
        let mut block = vec![0; stride * area.height as usize];
        for (key, slot) in glyphs {
            let Some(image) = self.images.get(&key) else {
                continue;
            };
            let pixels = rgba_pixels(image);
            let row = slot.width as usize * 4;
            let first = (slot.y - area.y) as usize * stride + (slot.x - area.x) as usize * 4;
            for (y, source) in pixels
                .chunks_exact(row)
                .take(slot.height as usize)
                .enumerate()
            {
                let at = first + y * stride;
                if let Some(out) = block.get_mut(at..at + row) {
                    out.copy_from_slice(source);
                }
            }
        }
        ctx.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: area.x,
                    y: area.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &block,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(area.width * 4),
                rows_per_image: Some(area.height),
            },
            wgpu::Extent3d {
                width: area.width,
                height: area.height,
                depth_or_array_layers: 1,
            },
        );
    }

    fn vertex_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.quads.len() * 6 * VERTEX_SIZE);
        for quad in &self.quads {
            match quad {
                Quad::Band { rect, color } => push_quad(
                    &mut bytes,
                    [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height],
                    [0.0; 4],
                    *color,
                    Mode::Solid,
                ),
                Quad::Glyph {
                    key,
                    image,
                    x,
                    y,
                    color,
                } => {
                    // A glyph with no slot (the atlas was too small) draws nothing, but keeps
                    // its vertices so that the ranges stay valid.
                    let (texels, color) = match self.layout.slot(*key) {
                        Some(slot) => (
                            [
                                f32_from(slot.x),
                                f32_from(slot.y),
                                f32_from(slot.x + slot.width),
                                f32_from(slot.y + slot.height),
                            ],
                            *color,
                        ),
                        None => ([0.0; 4], Rgba { a: 0, ..*color }),
                    };
                    let left = f32_from_i32(*x);
                    let top = f32_from_i32(*y);
                    let mode = match image.pixels {
                        GlyphPixels::Alpha(_) => Mode::Alpha,
                        GlyphPixels::Color(_) => Mode::Color,
                    };
                    push_quad(
                        &mut bytes,
                        [
                            left,
                            top,
                            left + f32_from(image.width),
                            top + f32_from(image.height),
                        ],
                        texels,
                        color,
                        mode,
                    );
                }
            }
        }
        bytes
    }
}

impl GpuDraw for GlyphDraw {
    fn begin_frame(&mut self) {
        self.quads.clear();
    }

    /// Places the glyphs of the frame in the atlas, then writes the new glyph images and the
    /// vertices.
    fn upload(&mut self, ctx: &GpuContext) {
        let mut frame = Vec::new();
        for quad in &self.quads {
            if let Quad::Glyph { key, image, .. } = quad {
                frame.push((*key, image.width, image.height));
                self.images.entry(*key).or_insert_with(|| Arc::clone(image));
            }
        }
        let placed = self.layout.place(&frame);
        let side = self.layout.side();
        let fresh = self.texture.as_ref().map(|(texture, _)| texture.width()) != Some(side);
        if fresh {
            self.make_texture(ctx, side);
        }
        // A new texture is all zeros: only the new glyphs need a write. The atlas of all
        // glyphs (4 MiB at the first side) was 3 ms of the first game frame on the Apple TV HD.
        if let Placed::Added(keys) = placed {
            let new = keys
                .into_iter()
                .filter_map(|key| Some((key, self.layout.slot(key)?)));
            for (area, glyphs) in rows(new) {
                self.write(ctx, area, glyphs);
            }
        } else {
            let layout = &self.layout;
            self.images.retain(|key, _| layout.slot(*key).is_some());
            self.write_all(ctx);
        }
        let bytes = self.vertex_bytes();
        ctx.write_vertices(&mut self.vertices, "glyph vertices", &bytes);
    }

    fn draw(&self, _ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        let (Some((_, bind_group)), Some(buffer)) = (&self.texture, &self.vertices) else {
            return;
        };
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(range, 0..1);
    }
}

/// The glyph image as RGBA with straight alpha (an alpha glyph is white with its coverage).
fn rgba_pixels(image: &GlyphImage) -> Vec<u8> {
    match &image.pixels {
        GlyphPixels::Alpha(alpha) => alpha
            .iter()
            .flat_map(|&a| [u8::MAX, u8::MAX, u8::MAX, a])
            .collect(),
        GlyphPixels::Color(rgba) => rgba.clone(),
    }
}

/// Two triangles for the rectangle `[left, top, right, bottom]`.
fn push_quad(bytes: &mut Vec<u8>, rect: [f32; 4], texels: [f32; 4], color: Rgba, mode: Mode) {
    let [left, top, right, bottom] = rect;
    let [u0, v0, u1, v1] = texels;
    let corners = [
        (left, top, u0, v0),
        (right, top, u1, v0),
        (left, bottom, u0, v1),
        (left, bottom, u0, v1),
        (right, top, u1, v0),
        (right, bottom, u1, v1),
    ];
    for (x, y, u, v) in corners {
        for value in [x, y, u, v] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&[color.r, color.g, color.b, color.a]);
        bytes.extend_from_slice(&(mode as u32).to_le_bytes());
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "atlas and target sizes are far below 2^24"
)]
fn f32_from(value: u32) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "scene coordinates are far below 2^24"
)]
fn f32_from_i32(value: i32) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: Slot, b: Slot) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    fn check_no_overlap<K: Copy + Eq + Hash>(layout: &AtlasLayout<K>) {
        let slots: Vec<Slot> = layout.slots().map(|(_, slot)| slot).collect();
        for (index, a) in slots.iter().enumerate() {
            assert!(a.x + a.width <= layout.side() && a.y + a.height <= layout.side());
            for b in &slots[index + 1..] {
                assert!(!overlap(*a, *b), "{a:?} and {b:?} overlap");
            }
        }
    }

    #[test]
    fn packer_fills_a_shelf_from_the_left() {
        let mut packer = ShelfPacker::new(64);
        let a = packer.allocate(10, 12).unwrap();
        let b = packer.allocate(20, 12).unwrap();
        let c = packer.allocate(5, 30).unwrap();
        assert_eq!((a.x, a.y), (0, 0));
        assert_eq!((b.x, b.y), (10, 0));
        assert_eq!((c.x, c.y), (0, 12));
        assert!(packer.allocate(65, 1).is_none());
        assert!(packer.allocate(0, 4).is_none());
    }

    #[test]
    fn packer_says_full() {
        let mut packer = ShelfPacker::new(16);
        for _ in 0..4 {
            assert!(packer.allocate(8, 8).is_some());
        }
        assert!(packer.allocate(8, 8).is_none());
        packer.clear();
        assert!(packer.allocate(16, 16).is_some());
    }

    #[test]
    fn layout_has_no_overlap() {
        let mut layout = AtlasLayout::new(128, 128);
        let frame: Vec<(u32, u32, u32)> = (0..60)
            .map(|key| (key, 3 + key % 11, 4 + (key * 7) % 13))
            .collect();
        assert_eq!(layout.place(&frame), Placed::Added((0..60).collect()));
        check_no_overlap(&layout);
        assert_eq!(layout.place(&frame), Placed::Added(Vec::new()));
    }

    #[test]
    fn layout_grows_and_keeps_all_keys() {
        let mut layout = AtlasLayout::new(16, 64);
        let first: Vec<(u32, u32, u32)> = (0..4).map(|key| (key, 8, 8)).collect();
        assert_eq!(layout.place(&first), Placed::Added(vec![0, 1, 2, 3]));
        let second: Vec<(u32, u32, u32)> = (4..8).map(|key| (key, 8, 8)).collect();
        assert_eq!(layout.place(&second), Placed::Rebuilt);
        assert_eq!(layout.side(), 32);
        assert!((0..8).all(|key| layout.slot(key).is_some()));
        check_no_overlap(&layout);
    }

    #[test]
    fn layout_at_the_maximum_keeps_only_the_frame() {
        let mut layout = AtlasLayout::new(16, 16);
        let old: Vec<(u32, u32, u32)> = (0..4).map(|key| (key, 8, 8)).collect();
        layout.place(&old);
        let frame: Vec<(u32, u32, u32)> = (10..13).map(|key| (key, 8, 8)).collect();
        assert_eq!(layout.place(&frame), Placed::Rebuilt);
        assert!((10..13).all(|key| layout.slot(key).is_some()));
        assert!((0..4).all(|key| layout.slot(key).is_none()));
        check_no_overlap(&layout);
    }

    #[test]
    fn layout_drops_what_never_fits() {
        let mut layout = AtlasLayout::new(16, 16);
        assert_eq!(layout.place(&[(1_u32, 20, 4), (2, 4, 4)]), Placed::Rebuilt);
        assert!(layout.slot(1).is_none());
        assert!(layout.slot(2).is_some());
    }

    #[test]
    fn new_glyphs_of_a_shelf_are_one_row() {
        let slot = |x, y, width, height| Slot {
            x,
            y,
            width,
            height,
        };
        let slots = [
            ('a', slot(10, 0, 5, 8)),
            ('b', slot(0, 12, 4, 4)),
            ('c', slot(15, 0, 6, 12)),
            ('d', slot(40, 0, 3, 9)),
        ];
        let rows = rows(slots.into_iter());
        let areas: Vec<Slot> = rows.iter().map(|(area, _)| *area).collect();
        assert_eq!(
            areas,
            [slot(10, 0, 11, 12), slot(40, 0, 3, 9), slot(0, 12, 4, 4)]
        );
        assert_eq!(rows[0].1, [slots[0], slots[2]]);
    }

    #[test]
    fn quads_have_six_vertices_of_24_bytes() {
        let mut bytes = Vec::new();
        push_quad(
            &mut bytes,
            [1.0, 2.0, 3.0, 4.0],
            [0.0; 4],
            Rgba {
                r: 1,
                g: 2,
                b: 3,
                a: 4,
            },
            Mode::Solid,
        );
        assert_eq!(bytes.len(), 6 * VERTEX_SIZE);
        assert_eq!(&bytes[16..20], &[1, 2, 3, 4]);
        assert_eq!(&bytes[20..24], &2_u32.to_le_bytes());
    }
}
