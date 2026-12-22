//! The ring picture of the play area on the GPU: the same pixels as
//! `Play::play_area_ring` of `da_frontend`, from the steps of `Play::play_area_tiles`. The tile atlas goes up once as palette indexes
//! (`shaders/tiles.wgsl` draws the steps in the colors of the palette of the scene, in one
//! pass). The frame of the start-up image goes up as indexes, and `shaders/palette.wgsl`
//! changes them into colors.

use da_ui_model::fog::{PlayAreaTiles, RING_PICTURE, RingPicture, RingRect, RingStep};

use super::context::{GpuContext, Viewport};
use super::fog::{texture, texture_entry, write};

const TILES_SHADER: &str = include_str!("shaders/tiles.wgsl");
const PALETTE_SHADER: &str = include_str!("shaders/palette.wgsl");

/// The tile size of the atlas, in pixels.
const TILE: i32 = 32;
/// The numbers of one step: its rect (4), its atlas corner (2), its kind and index (2).
const STEP_FLOATS: usize = 8;
const STEP_BYTES: u64 = (STEP_FLOATS * 4) as u64;

pub struct TilesDraw {
    pipeline: wgpu::RenderPipeline,
    palette_pipeline: wgpu::RenderPipeline,
    atlas_layout: wgpu::BindGroupLayout,
    /// The tile atlas as palette indexes, the number of tiles in a row and its bind group.
    atlas: Option<(i32, wgpu::BindGroup)>,
    indexes: wgpu::Texture,
    palette: wgpu::Texture,
    palette_inputs: wgpu::BindGroup,
    steps: wgpu::Buffer,
    /// The steps (or the picture of the CPU) and the palette that the ring texture shows
    /// now, to skip a ring that did not change (for example while the hero stands).
    drawn: Option<(Vec<u8>, Vec<u8>)>,
    viewport: Viewport,
}

impl TilesDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let atlas_layout = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("tile atlas"),
                entries: &[texture_entry(0)],
            });
        let palette_layout =
            ctx.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("ring palette"),
                    entries: &[texture_entry(0), texture_entry(1)],
                });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2, 2 => Float32x2];
        let steps_layout = wgpu::VertexBufferLayout {
            array_stride: STEP_BYTES,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        };
        let module = ctx.shader("ring tiles", TILES_SHADER);
        let pipeline = ctx.pipeline_with(
            "ring tiles",
            &module,
            &[Some(steps_layout)],
            &[&atlas_layout, &palette_layout],
            None,
            true,
        );
        let module = ctx.shader("ring palette", PALETTE_SHADER);
        let palette_pipeline =
            ctx.pipeline_with("ring palette", &module, &[], &[&palette_layout], None, true);
        let side = RING_PICTURE.cast_unsigned();
        let indexes = texture(
            ctx,
            "ring indexes",
            side,
            side,
            wgpu::TextureUsages::empty(),
        );
        let indexes_view = indexes.create_view(&wgpu::TextureViewDescriptor::default());
        let palette = texture(ctx, "ring palette", 256, 1, wgpu::TextureUsages::empty());
        let palette_view = palette.create_view(&wgpu::TextureViewDescriptor::default());
        let palette_inputs = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ring palette"),
            layout: &palette_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&indexes_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&palette_view),
                },
            ],
        });
        Self {
            pipeline,
            palette_pipeline,
            atlas_layout,
            atlas: None,
            indexes,
            palette,
            palette_inputs,
            steps: steps_buffer(ctx, 1024),
            drawn: None,
            viewport: ctx.viewport(side, side),
        }
    }

    /// Keeps the tile atlas: `width` × `height` palette indexes, [`TILE`] × [`TILE`] for each
    /// tile, tile `i` at column `i % (width / TILE)` (see `Play::tile_indexes` of `da_frontend`).
    pub fn set_atlas(&mut self, ctx: &GpuContext, width: u32, height: u32, indexes: &[u8]) {
        let rgba: Vec<u8> = indexes
            .iter()
            .flat_map(|&index| [index, 0, 0, 255])
            .collect();
        let atlas = texture(
            ctx,
            "tile atlas",
            width,
            height,
            wgpu::TextureUsages::empty(),
        );
        write(ctx, &atlas, &rgba);
        let view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let inputs = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tile atlas"),
            layout: &self.atlas_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        let columns = i32::try_from(width).unwrap_or(0) / TILE;
        self.atlas = Some((columns, inputs));
    }

    /// The ring texture now shows something else (a picture of the CPU).
    pub fn forget(&mut self) {
        self.drawn = None;
    }

    /// Records the passes that draw the ring picture of `tiles` into `ring` (straight RGBA,
    /// [`RING_PICTURE`] × [`RING_PICTURE`]), and gives whether the ring changed: the same
    /// steps and palette as the last ring record nothing. `None` with no atlas or a picture
    /// of another size.
    pub fn encode(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        tiles: &PlayAreaTiles,
        ring: &wgpu::TextureView,
    ) -> Option<bool> {
        let (columns, atlas) = self.atlas.as_ref()?;
        let palette: Vec<u8> = tiles.palette.iter().take(256).flatten().copied().collect();
        if palette.len() != 256 * 4 {
            return None;
        }
        let side = usize::try_from(RING_PICTURE).ok()?;
        // The first byte tells steps (0) from a picture (1).
        let content: Vec<u8> = match &tiles.ring.picture {
            RingPicture::Steps(steps) => std::iter::once(0)
                .chain(
                    step_floats(steps, *columns)
                        .iter()
                        .flat_map(|value| value.to_le_bytes()),
                )
                .collect(),
            RingPicture::Frame(frame) => {
                let image = &frame.image;
                if image.width != side || image.height != side || frame.shown.len() != side * side {
                    return None;
                }
                std::iter::once(1)
                    .chain(image.pixels.iter().copied())
                    .chain(frame.shown.iter().map(|&shown| u8::from(shown)))
                    .collect()
            }
        };
        if self
            .drawn
            .as_ref()
            .is_some_and(|(drawn, colors)| *drawn == content && *colors == palette)
        {
            return Some(false);
        }
        let count = match &tiles.ring.picture {
            RingPicture::Steps(steps) => {
                let bytes = &content[1..];
                if (bytes.len() as u64) > self.steps.size() {
                    self.steps = steps_buffer(ctx, steps.len().next_power_of_two());
                }
                ctx.write_buffer(&self.steps, bytes);
                Some(u32::try_from(steps.len()).ok()?)
            }
            RingPicture::Frame(frame) => {
                let rgba: Vec<u8> = frame
                    .image
                    .pixels
                    .iter()
                    .zip(&frame.shown)
                    .flat_map(|(&index, &shown)| [index, if shown { 255 } else { 0 }, 0, 255])
                    .collect();
                write(ctx, &self.indexes, &rgba);
                None
            }
        };
        self.drawn = Some((content, palette.clone()));
        write(ctx, &self.palette, &palette);
        if let Some(count) = count {
            let mut pass = begin(encoder, "ring tiles", ring);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.viewport.bind_group, &[]);
            pass.set_bind_group(1, atlas, &[]);
            pass.set_bind_group(2, &self.palette_inputs, &[]);
            pass.set_vertex_buffer(0, self.steps.slice(..));
            pass.draw(0..6, 0..count);
            return Some(true);
        }
        let mut pass = begin(encoder, "ring palette", ring);
        pass.set_pipeline(&self.palette_pipeline);
        pass.set_bind_group(0, &self.viewport.bind_group, &[]);
        pass.set_bind_group(1, &self.palette_inputs, &[]);
        pass.draw(0..3, 0..1);
        Some(true)
    }
}

fn steps_buffer(ctx: &GpuContext, steps: usize) -> wgpu::Buffer {
    ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ring steps"),
        size: STEP_BYTES * steps.max(1) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// A render pass that clears `view` to transparent black.
pub fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// The instance numbers of `steps` for `shaders/tiles.wgsl`, with `columns` tiles in each
/// row of the atlas. A tile is cut to its clip rect.
#[expect(
    clippy::cast_precision_loss,
    reason = "ring and atlas positions are small integers, exact in f32"
)]
fn step_floats(steps: &[RingStep], columns: i32) -> Vec<f32> {
    let mut floats = Vec::with_capacity(steps.len() * STEP_FLOATS);
    for step in steps {
        let (rect, atlas, kind, index): (RingRect, [i32; 2], f32, u8) = match *step {
            RingStep::Fill { rect, index } => (rect, [0, 0], 0.0, index),
            RingStep::Tile {
                tile,
                left,
                top,
                transparent,
                clip,
            } => {
                let rect = [
                    left.max(clip[0]),
                    top.max(clip[1]),
                    (left + TILE).min(clip[2]),
                    (top + TILE).min(clip[3]),
                ];
                let tile = i32::from(tile);
                let corner = [
                    (tile % columns.max(1)) * TILE + rect[0] - left,
                    (tile / columns.max(1)) * TILE + rect[1] - top,
                ];
                (rect, corner, if transparent { 2.0 } else { 1.0 }, 0)
            }
        };
        if rect[0] >= rect[2] || rect[1] >= rect[3] {
            floats.extend([0.0; STEP_FLOATS]);
            continue;
        }
        floats.extend(rect.map(|value| value as f32));
        floats.extend(atlas.map(|value| value as f32));
        floats.extend([kind, f32::from(index)]);
    }
    floats
}
