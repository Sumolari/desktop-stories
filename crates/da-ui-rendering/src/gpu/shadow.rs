//! Shadows and glows on the GPU.
//!
//! The mask is the same blurred mask as on the CPU ([`crate::cpu::effects::ShadowMask`], which
//! uses [`crate::blur`]). The CPU makes it once per [`CacheKey`]; the GPU keeps it as an `R8`
//! texture and draws it as one quad in the shadow color. An inner shadow also keeps the shape
//! coverage (a second mask with no blur) and multiplies by it, as the CPU clips to the shape.
//!
//! The parameters of the shadows of a frame go in one uniform buffer, one slot each (a
//! dynamic offset); each mask keeps one bind group. A new buffer and a new bind group for
//! each shadow that moved cost much on the Apple TV HD.
//!
//! Use: [`ShadowDraw::push`] for each shadow item (it gives the range to draw), then
//! [`GpuDraw::upload`] and [`GpuDraw::draw`] as for each [`GpuDraw`]. Call
//! [`ShadowDraw::keep_only`] with the keys of the scene: it drops the masks that were not used
//! for the longest time when the masks do not fit in the budget of [`Recent`].
//!
//! For the warm-up, [`ShadowDraw::make_later`] gives a mask to a thread of its own, and
//! [`ShadowDraw::take_made`] keeps the masks that it made: on the Apple TV HD the blur of
//! one large shadow took up to 15 ms of a frame.

use std::collections::hash_map::Entry as Slot;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use da_ui_model::{CacheKey, ImageShadow, PointF, Rgba, Shadow};
use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::context::{GpuContext, GpuDraw, f32_bytes};
use crate::cpu::effects::ShadowMask;
use crate::recent::{MASK_BUDGET_BYTES, Recent};
use crate::{Texture, TextureSlot};

/// Group 0 is the viewport of [`GpuContext::shader`]; group 1 is one shadow.
const SHADER: &str = "
struct Params {
    // mask origin, mask size
    mask: vec4<f32>,
    // clip origin, clip size
    clip: vec4<f32>,
    // straight color, 0..1
    color: vec4<f32>,
    // x: clip on (1) or off (0); y, z: the factor of the mask and of the clip
    flags: vec4<f32>,
}

@group(1) @binding(0) var<uniform> params: Params;
@group(1) @binding(1) var mask: texture_2d<f32>;
@group(1) @binding(2) var clip: texture_2d<f32>;
@group(1) @binding(3) var smooth_sampler: sampler;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    var corners = array(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
                        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0));
    return to_clip(params.mask.xy + corners[index] * params.mask.zw);
}

// The coverage at `at` (pixels from the mask origin) of a mask kept at 1 / `factor` of its
// size: a line between the centers of the small pixels, as
// `blur::scale_up` does on the CPU. The sampler mixes the four pixels: with four loads for
// each pixel, the three shadows of a lifted row of a list took 5.5 ms on the Apple TV HD.
fn coverage(t: texture_2d<f32>, at: vec2<f32>, factor: f32) -> f32 {
    let place = at / (factor * vec2<f32>(textureDimensions(t)));
    return textureSampleLevel(t, smooth_sampler, place, 0.0).r;
}

@fragment
fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = position.xy + viewport.origin;
    var cover = coverage(mask, pixel - params.mask.xy, params.flags.y);
    if params.flags.x > 0.5 {
        let at = pixel - params.clip.xy;
        if any(at < vec2<f32>(0.0, 0.0)) || any(at > params.clip.zw) {
            return vec4<f32>(0.0, 0.0, 0.0, 0.0);
        }
        cover = cover * coverage(clip, at, params.flags.z);
    }
    let alpha = params.color.a * cover;
    return vec4<f32>(params.color.rgb * alpha, alpha);
}
";

/// The byte size of `Params` in [`SHADER`]: four `vec4<f32>`.
const PARAMS_SIZE: u64 = 64;

/// The distance between two parameter slots: the largest `min_uniform_buffer_offset_alignment`.
const SLOT_BYTES: usize = 256;

/// The smallest parameter buffer: the slots of 64 shadows.
const MIN_PARAMS_BYTES: u64 = 64 * SLOT_BYTES as u64;

/// One alpha mask on the GPU: an `R8` texture at 1 / `factor` of the mask size (see
/// [`ShadowMask`]); the shader scales it up as `crate::blur::scale_up` does.
struct GpuMask {
    view: wgpu::TextureView,
    /// The mask size, in scene pixels.
    width: u32,
    height: u32,
    factor: u32,
    /// The bytes of the texture.
    bytes: usize,
}

impl GpuMask {
    fn bytes(&self) -> usize {
        self.bytes
    }
}

struct Entry {
    mask: ShadowMask,
    texture: GpuMask,
    /// For an inner shadow: the coverage of the shape and its mask.
    clip: Option<(ShadowMask, GpuMask)>,
    group: KeptGroup,
}

/// The bind group of a mask, with the [`ShadowDraw::generation`] of the parameter buffer
/// that it binds. The group goes with its mask, so a group never shows an old mask.
type KeptGroup = Option<(u64, wgpu::BindGroup)>;

/// One shadow of the frame: the key of its mask, and the byte offset of its parameters.
struct Item {
    key: CacheKey,
    image: bool,
    offset: u32,
}

impl Entry {
    /// The bytes that the entry keeps, on the CPU and on the GPU.
    fn bytes(&self) -> usize {
        let clip = self
            .clip
            .as_ref()
            .map_or(0, |(mask, texture)| mask.bytes() + texture.bytes());
        self.mask.bytes() + self.texture.bytes() + clip
    }
}

/// The shadows of the GPU back end: the pipeline, the masks by [`CacheKey`], and the bind
/// groups of the frame.
pub struct ShadowDraw {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// A 1 × 1 mask for the clip binding of an outer shadow.
    no_clip: GpuMask,
    entries: HashMap<CacheKey, Entry>,
    /// The masks of [`ImageShadow`]s, with the texture slot of their picture.
    image_entries: HashMap<CacheKey, (TextureSlot, ShadowMask, GpuMask, KeptGroup)>,
    /// The alpha of each texture (white, premultiplied) that an [`ImageShadow`] can use. The
    /// game view changes at each frame and casts no shadow, so it is not kept.
    alphas: HashMap<TextureSlot, Pixmap>,
    /// The frames that used each kept mask.
    recent: Recent,
    /// The shadows of the frame, in push order.
    items: Vec<Item>,
    /// The parameters of [`Self::items`], one slot each.
    params: Vec<u8>,
    buffer: Option<wgpu::Buffer>,
    /// Grows at each new [`Self::buffer`]: the bind groups of an older one are no use.
    generation: u64,
    /// The bind group and the offset of each item, from [`GpuDraw::upload`]; `None` for a
    /// mask that went.
    groups: Vec<Option<(wgpu::BindGroup, u32)>>,
    /// The thread of [`Self::make_later`]: `Err` where there is none (the web).
    maker: Option<Result<Maker, ()>>,
    /// The masks of [`Self::take_made`] since the last [`Self::keep_only`]: they count as
    /// used, as the masks that a frame made.
    fresh: HashSet<CacheKey>,
}

/// The most mask textures that one [`ShadowDraw::take_made`] makes: in the journal warm-up,
/// one step that took all made masks took 6 ms on the Apple TV HD.
const MASKS_PER_TAKE: usize = 8;

/// The mask of a shadow, and for an inner shadow the coverage of its shape.
type Masks = (ShadowMask, Option<ShadowMask>);

/// The masks of `shadow`. `None` if the shape has no area.
fn make_masks(shadow: &Shadow) -> Option<Masks> {
    let mask = ShadowMask::new(shadow)?;
    let clip = if shadow.inset {
        Some(ShadowMask::new(&coverage_of(shadow))?)
    } else {
        None
    };
    Some((mask, clip))
}

struct Maker {
    jobs: Sender<Shadow>,
    done: Receiver<(CacheKey, Option<Masks>)>,
    waiting: HashSet<CacheKey>,
}

impl Maker {
    fn start() -> Result<Self, ()> {
        if cfg!(target_family = "wasm") {
            return Err(());
        }
        let (jobs, todo) = mpsc::channel::<Shadow>();
        let (made, done) = mpsc::channel();
        std::thread::Builder::new()
            .name("shadow masks".to_owned())
            .spawn(move || {
                for shadow in todo {
                    if made.send((shadow.mask_key(), make_masks(&shadow))).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| ())?;
        Ok(Self {
            jobs,
            done,
            waiting: HashSet::new(),
        })
    }
}

impl ShadowDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shadow"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: true,
                            min_binding_size: wgpu::BufferSize::new(PARAMS_SIZE),
                        },
                        count: None,
                    },
                    texture_entry(1),
                    texture_entry(2),
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let module = ctx.shader("shadow", SHADER);
        let pipeline = ctx.pipeline("shadow", &module, &[], &[&layout]);
        let no_clip = upload(ctx, &[0xff], 1, 1);
        Self {
            pipeline,
            layout,
            no_clip,
            entries: HashMap::new(),
            image_entries: HashMap::new(),
            recent: Recent::new(),
            alphas: HashMap::new(),
            items: Vec::new(),
            params: Vec::new(),
            buffer: None,
            generation: 0,
            groups: Vec::new(),
            maker: None,
            fresh: HashSet::new(),
        }
    }

    /// Has the mask of `shadow` made on the thread, if it is new. False where there is no
    /// thread: then a push makes it.
    pub fn make_later(&mut self, shadow: &Shadow) -> bool {
        let key = shadow.mask_key();
        if self.entries.contains_key(&key) {
            return true;
        }
        let Ok(maker) = self.maker.get_or_insert_with(Maker::start) else {
            return false;
        };
        if maker.waiting.contains(&key) {
            return true;
        }
        if maker.jobs.send(shadow.clone()).is_err() {
            return false;
        }
        maker.waiting.insert(key);
        true
    }

    /// Keeps the masks that the thread made, [`MASKS_PER_TAKE`] at most (more wait for the
    /// next call). True while it makes more, or more wait.
    pub fn take_made(&mut self, ctx: &GpuContext) -> bool {
        let Some(Ok(maker)) = &mut self.maker else {
            return false;
        };
        let mut count = 0;
        loop {
            if count >= MASKS_PER_TAKE {
                return true;
            }
            match maker.done.try_recv() {
                Ok((key, masks)) => {
                    maker.waiting.remove(&key);
                    if let Some(masks) = masks
                        && !self.entries.contains_key(&key)
                    {
                        count += 1 + usize::from(masks.1.is_some());
                        self.entries.insert(key, Entry::of_masks(ctx, masks));
                        self.fresh.insert(key);
                    }
                }
                Err(TryRecvError::Empty) => return !maker.waiting.is_empty(),
                Err(TryRecvError::Disconnected) => {
                    maker.waiting.clear();
                    return false;
                }
            }
        }
    }

    /// Adds `shadow` to the frame. Makes its mask if its key is new. Gives the range to draw;
    /// an empty range if the shape has no area.
    pub fn push(&mut self, ctx: &GpuContext, shadow: &Shadow) -> Range<u32> {
        let values = self.shape_params(ctx, shadow);
        self.push_item(shadow.mask_key(), false, values)
    }

    /// Adds `shadow` (the shadow of the alpha of a picture) to the frame, as
    /// [`ShadowDraw::push`].
    pub fn push_image(&mut self, ctx: &GpuContext, shadow: &ImageShadow) -> Range<u32> {
        let values = self.image_params(ctx, shadow);
        self.push_item(shadow.mask_key(), true, values)
    }

    fn push_item(&mut self, key: CacheKey, image: bool, values: Option<[f32; 16]>) -> Range<u32> {
        let at = u32::try_from(self.items.len()).unwrap_or(u32::MAX);
        let (Some(values), Ok(offset)) = (values, u32::try_from(self.params.len())) else {
            return at..at;
        };
        self.params.extend(f32_bytes(&values));
        self.params.resize(offset as usize + SLOT_BYTES, 0);
        self.items.push(Item { key, image, offset });
        at..at + 1
    }

    /// The parameters of `shadow`; makes its mask if its key is new.
    fn shape_params(&mut self, ctx: &GpuContext, shadow: &Shadow) -> Option<[f32; 16]> {
        let entry = match self.entries.entry(shadow.mask_key()) {
            Slot::Occupied(slot) => slot.into_mut(),
            Slot::Vacant(slot) => slot.insert(Entry::new(ctx, shadow)?),
        };
        let origin = entry.mask.origin(shadow)?;
        let clip = match &entry.clip {
            Some((mask, texture)) => Some((texture, mask.origin(&coverage_of(shadow))?)),
            None => None,
        };
        let (clip_mask, clip_origin) = clip.unwrap_or((&self.no_clip, (0, 0)));
        Some(params(
            (&entry.texture, origin),
            (clip_mask, clip_origin),
            clip.is_some(),
            shadow.color,
        ))
    }

    /// The parameters of `shadow`; makes its mask if its key is new.
    fn image_params(&mut self, ctx: &GpuContext, shadow: &ImageShadow) -> Option<[f32; 16]> {
        let slot = TextureSlot::from(shadow.image.texture);
        let (_, mask, texture, _) = match self.image_entries.entry(shadow.mask_key()) {
            Slot::Occupied(entry) => entry.into_mut(),
            Slot::Vacant(entry) => {
                let mask = ShadowMask::of_image(self.alphas.get(&slot)?, shadow)?;
                let texture = upload_mask(ctx, &mask);
                entry.insert((slot, mask, texture, None))
            }
        };
        let origin = mask.image_origin(shadow);
        Some(params(
            (texture, origin),
            (&self.no_clip, (0, 0)),
            false,
            shadow.color,
        ))
    }

    /// Keeps the alpha of `texture` for the shadows of its pictures, and drops the masks
    /// that the old texture of `slot` made.
    pub fn set_texture(&mut self, slot: TextureSlot, texture: &Texture) {
        self.image_entries.retain(|_, (used, ..)| *used != slot);
        if slot == TextureSlot::GameView {
            return;
        }
        let Some(mut pixmap) = Pixmap::new(texture.width, texture.height) else {
            return;
        };
        for (pixel, rgba) in pixmap
            .pixels_mut()
            .iter_mut()
            .zip(texture.rgba.as_chunks::<4>().0)
        {
            let alpha = rgba[3];
            *pixel = PremultipliedColorU8::from_rgba(alpha, alpha, alpha, alpha)
                .unwrap_or(PremultipliedColorU8::TRANSPARENT);
        }
        self.alphas.insert(slot, pixmap);
    }

    /// Puts the alpha of `texture` into the alpha of `slot` at `origin`, as
    /// [`crate::Renderer::set_texture_part`], and drops the masks that the texture made.
    pub fn set_texture_part(&mut self, slot: TextureSlot, origin: (u32, u32), texture: &Texture) {
        self.image_entries.retain(|_, (used, ..)| *used != slot);
        let Some(alphas) = self.alphas.get_mut(&slot) else {
            return;
        };
        let width = alphas.width();
        if !texture.fits_at(origin, (width, alphas.height())) {
            return;
        }
        let part = Texture {
            width: texture.width,
            height: texture.height,
            rgba: texture
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|rgba| [rgba[3]; 4])
                .collect(),
            premultiplied: true,
            smooth: false,
        };
        part.copy_into(alphas.data_mut(), width, origin);
    }

    pub fn remove_texture(&mut self, slot: TextureSlot) {
        self.image_entries.retain(|_, (used, ..)| *used != slot);
        self.alphas.remove(&slot);
    }

    /// The frame used the masks of `used`. Drops the masks that were not used for the longest
    /// time, when the masks do not fit in the budget.
    pub fn keep_only(&mut self, used: &HashSet<CacheKey>) {
        let joined: HashSet<CacheKey>;
        let used = if self.fresh.is_empty() {
            used
        } else {
            joined = used.union(&self.fresh).copied().collect();
            &joined
        };
        let kept = self
            .entries
            .iter()
            .map(|(key, entry)| (*key, entry.bytes()))
            .chain(
                self.image_entries
                    .iter()
                    .map(|(key, (_, mask, texture, _))| (*key, mask.bytes() + texture.bytes())),
            );
        let drop = self.recent.end_frame(used, kept, MASK_BUDGET_BYTES);
        self.entries.retain(|key, _| !drop.contains(key));
        self.image_entries.retain(|key, _| !drop.contains(key));
        self.fresh.clear();
    }

    /// The number of masks kept.
    #[must_use]
    pub fn cached(&self) -> usize {
        self.entries.len() + self.image_entries.len()
    }
}

/// The parameters of one shadow: the origin of its mask in scene pixels and its size, the
/// origin and the size of the clip mask (used when `clip_on`), and the color.
fn params(
    (mask, origin): (&GpuMask, (i32, i32)),
    (clip, clip_origin): (&GpuMask, (i32, i32)),
    clip_on: bool,
    color: Rgba,
) -> [f32; 16] {
    #[expect(
        clippy::cast_precision_loss,
        reason = "pixel positions and sizes are far below 2^24"
    )]
    let params: [f32; 16] = [
        origin.0 as f32,
        origin.1 as f32,
        mask.width as f32,
        mask.height as f32,
        clip_origin.0 as f32,
        clip_origin.1 as f32,
        clip.width as f32,
        clip.height as f32,
        unit(color.r),
        unit(color.g),
        unit(color.b),
        unit(color.a),
        if clip_on { 1.0 } else { 0.0 },
        mask.factor as f32,
        clip.factor as f32,
        0.0,
    ];
    params
}

/// The bind group of one mask: the parameter buffer (at a dynamic offset), the mask and
/// its clip mask.
fn params_group(
    ctx: &GpuContext,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    mask: &GpuMask,
    clip: &GpuMask,
) -> wgpu::BindGroup {
    ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(PARAMS_SIZE),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&mask.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&clip.view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&ctx.linear),
            },
        ],
    })
}

impl GpuDraw for ShadowDraw {
    fn begin_frame(&mut self) {
        self.items.clear();
        self.params.clear();
    }

    /// The masks go to the GPU in [`ShadowDraw::push`]; the parameters go here.
    fn upload(&mut self, ctx: &GpuContext) {
        self.groups.clear();
        if self.items.is_empty() {
            return;
        }
        let size = self.params.len() as u64;
        if self
            .buffer
            .as_ref()
            .is_none_or(|buffer| buffer.size() < size)
        {
            self.buffer = Some(ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shadow params"),
                size: size.next_power_of_two().max(MIN_PARAMS_BYTES),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.generation += 1;
        }
        let Self {
            layout,
            no_clip,
            entries,
            image_entries,
            items,
            params,
            buffer: Some(buffer),
            generation,
            groups,
            ..
        } = self
        else {
            return;
        };
        ctx.write_buffer(buffer, params);
        for item in items.iter() {
            let found = if item.image {
                image_entries
                    .get_mut(&item.key)
                    .map(|(_, _, texture, kept)| (&*texture, &*no_clip, kept))
            } else {
                entries.get_mut(&item.key).map(|entry| {
                    let clip = entry.clip.as_ref().map_or(&*no_clip, |(_, clip)| clip);
                    (&entry.texture, clip, &mut entry.group)
                })
            };
            groups.push(found.map(|(mask, clip, kept)| {
                let group = match kept {
                    Some((made, group)) if made == generation => group.clone(),
                    _ => {
                        let group = params_group(ctx, layout, buffer, mask, clip);
                        *kept = Some((*generation, group.clone()));
                        group
                    }
                };
                (group, item.offset)
            }));
        }
    }

    fn draw(&self, _ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        for index in range {
            let Some(Some((bind_group, offset))) = usize::try_from(index)
                .ok()
                .and_then(|index| self.groups.get(index))
            else {
                continue;
            };
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(1, bind_group, &[*offset]);
            pass.draw(0..6, 0..1);
        }
    }
}

impl Entry {
    fn new(ctx: &GpuContext, shadow: &Shadow) -> Option<Self> {
        Some(Self::of_masks(ctx, make_masks(shadow)?))
    }

    fn of_masks(ctx: &GpuContext, (mask, clip): Masks) -> Self {
        let texture = upload_mask(ctx, &mask);
        let clip = clip.map(|clip| {
            let texture = upload_mask(ctx, &clip);
            (clip, texture)
        });
        Self {
            mask,
            texture,
            clip,
            group: None,
        }
    }
}

/// A shadow whose mask is the plain coverage of the shape of `shadow`: no blur, spread or
/// offset.
fn coverage_of(shadow: &Shadow) -> Shadow {
    Shadow {
        cache: shadow.cache,
        shape: shadow.shape.clone(),
        offset: PointF::new(0.0, 0.0),
        blur_px: 0.0,
        spread_px: 0.0,
        color: Rgba::rgb(0xff, 0xff, 0xff),
        inset: false,
    }
}

/// The coverage of the mask as an `R8` texture.
fn upload_mask(ctx: &GpuContext, mask: &ShadowMask) -> GpuMask {
    let pixels = mask.pixels();
    let (width, height) = pixels.small;
    GpuMask {
        width: pixels.size.0,
        height: pixels.size.1,
        factor: pixels.factor,
        ..upload(ctx, pixels.alpha, width, height)
    }
}

fn upload(ctx: &GpuContext, alpha: &[u8], width: u32, height: u32) -> GpuMask {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow mask"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    ctx.write_texture(
        texture.as_image_copy(),
        alpha,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width),
            rows_per_image: None,
        },
        size,
    );
    GpuMask {
        view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
        width,
        height,
        factor: 1,
        bytes: alpha.len(),
    }
}

fn unit(value: u8) -> f32 {
    f32::from(value) / 255.0
}

#[cfg(test)]
mod tests {
    use da_ui_model::{CacheKey, PointF, RectF, Rgba, Shadow, Shape};

    use super::{MASKS_PER_TAKE, ShadowDraw};
    use crate::gpu::{GpuContext, Headless, headless};

    /// One take makes [`MASKS_PER_TAKE`] masks at most, and the next takes make the rest.
    #[test]
    fn a_take_makes_a_few_masks_and_the_next_takes_the_rest() {
        let Some(Headless { device, queue, .. }) =
            pollster::block_on(headless()).expect("the adapter gives a device")
        else {
            return;
        };
        let ctx = GpuContext::new(device, queue);
        let mut shadows = ShadowDraw::new(&ctx);
        let count = 3 * MASKS_PER_TAKE;
        for index in 0..count {
            let width = f32::from(u16::try_from(index).unwrap());
            let shadow = Shadow {
                cache: CacheKey(u64::try_from(index).unwrap() + 1),
                shape: Shape::Rect(RectF::new(0.0, 0.0, 20.0 + width, 10.0)),
                offset: PointF::new(0.0, 0.0),
                blur_px: 4.0,
                spread_px: 0.0,
                color: Rgba::rgb(0, 0, 0),
                inset: false,
            };
            assert!(shadows.make_later(&shadow), "the thread takes the mask");
        }
        // The thread makes all masks before the first take.
        std::thread::sleep(std::time::Duration::from_secs(1));
        let start = std::time::Instant::now();
        let mut takes = Vec::new();
        loop {
            let before = shadows.cached();
            let more = shadows.take_made(&ctx);
            takes.push(shadows.cached() - before);
            if !more {
                break;
            }
            assert!(start.elapsed().as_secs() < 30, "the thread makes the masks");
            std::thread::yield_now();
        }
        assert_eq!(takes[0], MASKS_PER_TAKE, "the first take: {takes:?}");
        assert!(
            takes.iter().all(|&made| made <= MASKS_PER_TAKE),
            "{takes:?}"
        );
        assert_eq!(shadows.cached(), count);
    }
}
