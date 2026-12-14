//! The blocks of the play area on the GPU (`shaders/fog.wgsl`): the same picture as
//! [`crate::fog::FogRenderer::blocks`], with no work for each pixel on the CPU. For each game
//! tick the CPU only uploads the ring picture and a few numbers; the fog masks go up once for
//! each canvas.

use da_ui_model::IntRect;
use da_ui_model::fog::{
    BlockGrid, FogMasks, PlayAreaRing, PlayAreaTiles, RING_PICTURE, RingPlan, RingStyle, RingZone,
    grayscale_matrix, look, ring_plan, ring_regions, sepia_matrix, to_floats,
};
use da_ui_model::layout::GAME_TILE;

use super::context::{GpuContext, TARGET_FORMAT, Viewport};
use super::tiles::{TilesDraw, begin};

const SHADER: &str = include_str!("shaders/fog.wgsl");

/// The most black bars: one for each side.
const CLOSED_BARS: usize = 4;

/// The size of the uniform `Fog` of the shader: 16 vectors of 4 numbers.
const UNIFORM_BYTES: u64 = 16 * 16;

/// The blocks of one picture: the commands that make them (the renderer submits them with
/// its next frame, in one submit), and the texture and its size.
pub struct FogOut {
    /// `None` when the blocks did not change.
    pub commands: Option<wgpu::CommandBuffer>,
    pub texture: wgpu::Texture,
    pub size: (u32, u32),
}

/// The shader, its inputs and the target of the blocks.
pub struct FogDraw {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    ring: wgpu::Texture,
    ring_view: wgpu::TextureView,
    /// The ring picture from the tile steps.
    tiles: TilesDraw,
    /// The uniform bytes of the blocks in the target, or `None` when the target does not
    /// have the blocks of the ring texture.
    drawn: Option<Vec<u8>>,
    /// The fog masks of one grid: the fog in red, the tiles in color in green.
    masks: Option<(BlockGrid, wgpu::Texture)>,
    /// The blocks, the bind group of the inputs and the viewport of their size.
    target: Option<Target>,
}

struct Target {
    grid: BlockGrid,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    inputs: wgpu::BindGroup,
    viewport: Viewport,
}

impl FogDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let layout = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("fog"),
                entries: &[
                    texture_entry(0),
                    texture_entry(1),
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let module = ctx.shader("fog", SHADER);
        let pipeline = ctx.pipeline_with("fog", &module, &[], &[&layout], None, true);
        let uniforms = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fog"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let side = RING_PICTURE.cast_unsigned();
        let ring = texture(
            ctx,
            "fog ring",
            side,
            side,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let ring_view = ring.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            pipeline,
            layout,
            uniforms,
            ring,
            ring_view,
            tiles: TilesDraw::new(ctx),
            drawn: None,
            masks: None,
            target: None,
        }
    }

    /// Makes the blocks of `ring` with `masks`, and gives the texture and its size. `None` when
    /// the shader cannot: the dashed border lines (a debug toggle) and a ring picture of
    /// another size need [`crate::fog::FogRenderer`].
    pub fn draw(
        &mut self,
        ctx: &GpuContext,
        masks: &FogMasks,
        ring: &PlayAreaRing,
    ) -> Option<FogOut> {
        let side = usize::try_from(RING_PICTURE).ok()?;
        let picture = &ring.picture;
        if ring.border_lines
            || picture.width != side
            || picture.height != side
            || picture.rgba.len() != side * side * 4
        {
            return None;
        }
        let (width, height) = self.prepare(ctx, masks)?;
        write(ctx, &self.ring, &picture.rgba);
        self.tiles.forget();
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("fog") });
        let uniforms = uniform_bytes(&masks.grid, ring.style, ring.zone);
        self.encode_fog(ctx, &mut encoder, &uniforms)?;
        self.drawn = None;
        Some(FogOut {
            commands: Some(encoder.finish()),
            texture: self.target.as_ref()?.texture.clone(),
            size: (width, height),
        })
    }

    /// Keeps the tile atlas for [`Self::draw_tiles`] (see [`TilesDraw::set_atlas`]).
    pub fn set_atlas(&mut self, ctx: &GpuContext, width: u32, height: u32, indexes: &[u8]) {
        self.tiles.set_atlas(ctx, width, height, indexes);
    }

    /// As [`Self::draw`], with the ring picture drawn on the GPU from the steps of `tiles`.
    /// `None` with no atlas and for the dashed border lines.
    pub fn draw_tiles(
        &mut self,
        ctx: &GpuContext,
        masks: &FogMasks,
        tiles: &PlayAreaTiles,
    ) -> Option<FogOut> {
        if tiles.border_lines {
            return None;
        }
        let (width, height) = self.prepare(ctx, masks)?;
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ring"),
            });
        let ring_changed = self
            .tiles
            .encode(ctx, &mut encoder, tiles, &self.ring_view)?;
        let uniforms = uniform_bytes(&masks.grid, tiles.ring.style, tiles.ring.zone);
        let same = !ring_changed && self.drawn.as_ref() == Some(&uniforms);
        if !same {
            self.encode_fog(ctx, &mut encoder, &uniforms)?;
            self.drawn = Some(uniforms);
        }
        Some(FogOut {
            commands: (!same).then(|| encoder.finish()),
            texture: self.target.as_ref()?.texture.clone(),
            size: (width, height),
        })
    }

    /// Makes the masks texture and the target for the grid of `masks`, and gives its size.
    fn prepare(&mut self, ctx: &GpuContext, masks: &FogMasks) -> Option<(u32, u32)> {
        let grid = masks.grid;
        let (width, height) = (
            u32::try_from(grid.columns).ok()?.max(1),
            u32::try_from(grid.rows).ok()?.max(1),
        );
        if self.masks.as_ref().is_none_or(|(old, _)| *old != grid) {
            let rgba: Vec<u8> = masks
                .fog
                .iter()
                .zip(&masks.color)
                .flat_map(|(&fog, &color)| [fog, color, 0, 255])
                .collect();
            let texture = texture(
                ctx,
                "fog masks",
                width,
                height,
                wgpu::TextureUsages::empty(),
            );
            write(ctx, &texture, &rgba);
            self.masks = Some((grid, texture));
            self.target = None;
            self.drawn = None;
        }
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.grid != grid)
        {
            self.target = Some(self.target(ctx, grid, width, height)?);
        }
        Some((width, height))
    }

    /// Records the fog pass of the ring texture into the target.
    fn encode_fog(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        uniforms: &[u8],
    ) -> Option<()> {
        ctx.queue.write_buffer(&self.uniforms, 0, uniforms);
        let target = self.target.as_ref()?;
        let mut pass = begin(encoder, "fog", &target.view);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &target.viewport.bind_group, &[]);
        pass.set_bind_group(1, &target.inputs, &[]);
        pass.draw(0..3, 0..1);
        Some(())
    }

    fn target(&self, ctx: &GpuContext, grid: BlockGrid, width: u32, height: u32) -> Option<Target> {
        let (_, masks) = self.masks.as_ref()?;
        let texture = texture(
            ctx,
            "fog blocks",
            width,
            height,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let masks_view = masks.create_view(&wgpu::TextureViewDescriptor::default());
        let inputs = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fog"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.ring_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&masks_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.uniforms.as_entire_binding(),
                },
            ],
        });
        Some(Target {
            grid,
            texture,
            view,
            inputs,
            viewport: ctx.viewport(width, height),
        })
    }
}

pub(super) fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

/// A texture that the CPU writes (`COPY_DST`) and the shaders read, with `more` usages.
pub(super) fn texture(
    ctx: &GpuContext,
    label: &str,
    width: u32,
    height: u32,
    more: wgpu::TextureUsages,
) -> wgpu::Texture {
    ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TARGET_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | more,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

pub(super) fn write(ctx: &GpuContext, texture: &wgpu::Texture, rgba: &[u8]) {
    let size = texture.size();
    ctx.queue.write_texture(
        texture.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width * 4),
            rows_per_image: Some(size.height),
        },
        size,
    );
}

/// The bytes of the uniform `Fog` of the shader for a ring of `style` and `zone` on `grid`.
fn uniform_bytes(grid: &BlockGrid, style: RingStyle, zone: Option<RingZone>) -> Vec<u8> {
    let (plan, fog_rect, closed) = match ring_plan(style, zone) {
        RingPlan::Fog(zone) => {
            let regions = ring_regions(&zone, grid.ring_origin(), 1, grid.columns, grid.rows);
            let closed: Vec<IntRect> = regions.closed.iter().map(|bar| bar.rect).collect();
            (0, regions.fog, closed)
        }
        RingPlan::Opaque => (1, IntRect::new(0, 0, 0, 0), Vec::new()),
        RingPlan::Empty => (2, IntRect::new(0, 0, 0, 0), Vec::new()),
    };
    let rect = |r: IntRect| [r.x, r.y, r.width.cast_signed(), r.height.cast_signed()];
    let (origin_x, origin_y) = grid.ring_origin();
    let view = grid.view();
    let count = i32::try_from(closed.len().min(CLOSED_BARS)).unwrap_or(0);
    let mut ints: Vec<[i32; 4]> = vec![
        [origin_x, origin_y, view.x, view.y],
        [view.size, plan, count, RING_PICTURE],
        rect(fog_rect),
    ];
    for index in 0..CLOSED_BARS {
        ints.push(closed.get(index).copied().map_or([0; 4], rect));
    }
    let row = |r: [f32; 3]| [r[0], r[1], r[2], 0.0];
    let gray = grayscale_matrix(look::GRAYSCALE);
    let sepia = sepia_matrix(look::SEPIA);
    let mut floats: Vec<[f32; 4]> = vec![to_floats(look::PARCHMENT)];
    floats.extend(gray.map(row));
    floats.extend(sepia.map(row));
    floats.push([
        look::CONTRAST,
        look::BRIGHTNESS,
        look::SEPIA_ALPHA,
        look::CORNER_DOWN_ALPHA,
    ]);
    let tile = GAME_TILE.cast_signed();
    let mut bytes = Vec::with_capacity(usize::try_from(UNIFORM_BYTES).unwrap_or(0));
    for value in ints.iter().flatten() {
        bytes.extend(value.to_le_bytes());
    }
    for value in floats.iter().flatten() {
        bytes.extend(value.to_le_bytes());
    }
    for value in [tile, 0, 0, 0] {
        bytes.extend(value.to_le_bytes());
    }
    bytes
}
