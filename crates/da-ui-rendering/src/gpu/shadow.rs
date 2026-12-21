//! Shadows and glows on the GPU.
//!
//! The mask is the same blurred mask as on the CPU ([`crate::cpu::effects::ShadowMask`], which
//! uses [`crate::blur`]). The CPU makes it once per [`CacheKey`]; the GPU keeps it as an `R8`
//! texture and draws it as one quad in the shadow color. An inner shadow also keeps the shape
//! coverage (a second mask with no blur) and multiplies by it, as the CPU clips to the shape.
//!
//! Use: [`ShadowDraw::push`] for each shadow item (it gives the range to draw), then
//! [`GpuDraw::upload`] and [`GpuDraw::draw`] as for each [`GpuDraw`]. Call
//! [`ShadowDraw::keep_only`] with the keys of the scene: it drops the masks that were not used
//! for the longest time when the masks do not fit in the budget of [`Recent`].

use std::collections::hash_map::Entry as Slot;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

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

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    var corners = array(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
                        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0));
    return to_clip(params.mask.xy + corners[index] * params.mask.zw);
}

// The coverage at `at` (pixels from the mask origin) of a mask of `size` pixels, kept at
// 1 / `factor` of the size: a line between the centers of the small pixels, as
// `blur::scale_up` does on the CPU.
fn coverage(t: texture_2d<f32>, at: vec2<i32>, size: vec2<f32>, factor: f32) -> f32 {
    if at.x < 0 || at.y < 0 || at.x >= i32(size.x) || at.y >= i32(size.y) {
        return 0.0;
    }
    if factor <= 1.0 {
        return textureLoad(t, at, 0).r;
    }
    let last = vec2<i32>(textureDimensions(t)) - vec2<i32>(1, 1);
    let place = max((vec2<f32>(at) + 0.5) / factor - 0.5, vec2<f32>(0.0, 0.0));
    let low = min(vec2<i32>(floor(place)), last);
    let high = min(low + vec2<i32>(1, 1), last);
    let part = clamp(place - vec2<f32>(low), vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
    let top = mix(textureLoad(t, low, 0).r, textureLoad(t, vec2<i32>(high.x, low.y), 0).r, part.x);
    let bottom = mix(textureLoad(t, vec2<i32>(low.x, high.y), 0).r, textureLoad(t, high, 0).r, part.x);
    return mix(top, bottom, part.y);
}

@fragment
fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(floor(position.xy + viewport.origin));
    var cover = coverage(mask, pixel - vec2<i32>(params.mask.xy), params.mask.zw, params.flags.y);
    if params.flags.x > 0.5 {
        cover = cover * coverage(clip, pixel - vec2<i32>(params.clip.xy), params.clip.zw, params.flags.z);
    }
    let alpha = params.color.a * cover;
    return vec4<f32>(params.color.rgb * alpha, alpha);
}
";

/// The byte size of `Params` in [`SHADER`]: four `vec4<f32>`.
const PARAMS_SIZE: u64 = 64;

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
    groups: Groups,
}

/// The bind groups of one mask by their parameters ([`params`]), the last used last: a
/// shadow that does not move uses the same bind group in each frame. The groups go with
/// their mask, so a group never shows an old mask.
#[derive(Default)]
struct Groups(Vec<([u32; 16], wgpu::BindGroup)>);

/// The bind groups that a mask keeps: enough for a few shadows of one key at other places.
const KEPT_GROUPS: usize = 4;

impl Groups {
    /// The bind group of `params`; `make` makes it when the mask has none.
    fn get(
        &mut self,
        params: &[f32; 16],
        make: impl FnOnce() -> wgpu::BindGroup,
    ) -> wgpu::BindGroup {
        let key = params.map(f32::to_bits);
        let group = match self.0.iter().position(|(kept, _)| *kept == key) {
            Some(at) => self.0.remove(at).1,
            None => make(),
        };
        if self.0.len() == KEPT_GROUPS {
            self.0.remove(0);
        }
        self.0.push((key, group.clone()));
        group
    }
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
    image_entries: HashMap<CacheKey, (TextureSlot, ShadowMask, GpuMask, Groups)>,
    /// The alpha of each texture (white, premultiplied) that an [`ImageShadow`] can use. The
    /// game view changes at each frame and casts no shadow, so it is not kept.
    alphas: HashMap<TextureSlot, Pixmap>,
    /// The frames that used each kept mask.
    recent: Recent,
    /// One bind group for each shadow of the frame, in push order.
    items: Vec<wgpu::BindGroup>,
}

impl ShadowDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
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
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(PARAMS_SIZE),
                        },
                        count: None,
                    },
                    texture_entry(1),
                    texture_entry(2),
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
        }
    }

    /// Adds `shadow` to the frame. Makes its mask if its key is new. Gives the range to draw;
    /// an empty range if the shape has no area.
    pub fn push(&mut self, ctx: &GpuContext, shadow: &Shadow) -> Range<u32> {
        let group = self.bind_group(ctx, shadow);
        self.push_group(group)
    }

    /// Adds `shadow` (the shadow of the alpha of a picture) to the frame, as
    /// [`ShadowDraw::push`].
    pub fn push_image(&mut self, ctx: &GpuContext, shadow: &ImageShadow) -> Range<u32> {
        let group = self.image_bind_group(ctx, shadow);
        self.push_group(group)
    }

    fn push_group(&mut self, group: Option<wgpu::BindGroup>) -> Range<u32> {
        let at = u32::try_from(self.items.len()).unwrap_or(u32::MAX);
        match group {
            Some(bind_group) => {
                self.items.push(bind_group);
                at..at + 1
            }
            None => at..at,
        }
    }

    fn bind_group(&mut self, ctx: &GpuContext, shadow: &Shadow) -> Option<wgpu::BindGroup> {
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
        let values = params(
            (&entry.texture, origin),
            (clip_mask, clip_origin),
            clip.is_some(),
            shadow.color,
        );
        let texture = &entry.texture;
        Some(entry.groups.get(&values, || {
            params_group(ctx, &self.layout, &values, texture, clip_mask)
        }))
    }

    fn image_bind_group(
        &mut self,
        ctx: &GpuContext,
        shadow: &ImageShadow,
    ) -> Option<wgpu::BindGroup> {
        let slot = TextureSlot::from(shadow.image.texture);
        let (_, mask, texture, groups) = match self.image_entries.entry(shadow.mask_key()) {
            Slot::Occupied(entry) => entry.into_mut(),
            Slot::Vacant(entry) => {
                let mask = ShadowMask::of_image(self.alphas.get(&slot)?, shadow)?;
                let texture = upload_mask(ctx, &mask);
                entry.insert((slot, mask, texture, Groups::default()))
            }
        };
        let origin = mask.image_origin(shadow);
        let values = params(
            (texture, origin),
            (&self.no_clip, (0, 0)),
            false,
            shadow.color,
        );
        let texture = &*texture;
        Some(groups.get(&values, || {
            params_group(ctx, &self.layout, &values, texture, &self.no_clip)
        }))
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

/// The bind group of one shadow: its [`params`], its mask and its clip mask.
fn params_group(
    ctx: &GpuContext,
    layout: &wgpu::BindGroupLayout,
    params: &[f32; 16],
    mask: &GpuMask,
    clip: &GpuMask,
) -> wgpu::BindGroup {
    let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shadow params"),
        size: PARAMS_SIZE,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    ctx.queue.write_buffer(&buffer, 0, &f32_bytes(params));
    ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&mask.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&clip.view),
            },
        ],
    })
}

impl GpuDraw for ShadowDraw {
    fn begin_frame(&mut self) {
        self.items.clear();
    }

    /// The masks and the parameters go to the GPU in [`ShadowDraw::push`].
    fn upload(&mut self, _ctx: &GpuContext) {}

    fn draw(&self, _ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        for index in range {
            let Some(bind_group) = usize::try_from(index)
                .ok()
                .and_then(|index| self.items.get(index))
            else {
                continue;
            };
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(1, bind_group, &[]);
            pass.draw(0..6, 0..1);
        }
    }
}

impl Entry {
    fn new(ctx: &GpuContext, shadow: &Shadow) -> Option<Self> {
        let mask = ShadowMask::new(shadow)?;
        let texture = upload_mask(ctx, &mask);
        let clip = if shadow.inset {
            let clip = ShadowMask::new(&coverage_of(shadow))?;
            let texture = upload_mask(ctx, &clip);
            Some((clip, texture))
        } else {
            None
        };
        Some(Self {
            mask,
            texture,
            clip,
            groups: Groups::default(),
        })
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
    ctx.queue.write_texture(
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
