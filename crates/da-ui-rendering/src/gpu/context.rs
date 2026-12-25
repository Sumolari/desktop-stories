//! The shared GPU state of the `wgpu` back end, and the plug-in shape for each kind of item.
//!
//! # API for the modules that draw (paths, glyphs, shadows)
//!
//! - [`GpuContext`] holds the device, the queue, the target format ([`TARGET_FORMAT`], RGBA8
//!   with no sRGB conversion, as the CPU back end blends) and the stencil format
//!   ([`STENCIL_FORMAT`]).
//! - Bind group 0 of each pipeline is the viewport: [`GpuContext::viewport_layout`]. In WGSL:
//!   `struct Viewport { size: vec2<f32>, pad: vec2<f32> }` and
//!   `@group(0) @binding(0) var<uniform> viewport: Viewport;`. Vertex positions are in device
//!   pixels, origin top left, y down. Use [`VIEWPORT_WGSL`] (paste it at the top of a shader with
//!   `concat!`/`format!`, or call [`GpuContext::shader`], which puts it in front of the source).
//!   It gives `fn to_clip(p: vec2<f32>) -> vec4<f32>`.
//! - Colors out of a fragment shader are premultiplied alpha. Make each pipeline with
//!   [`GpuContext::pipeline`]: it sets group 0, premultiplied blending, the target format and
//!   the stencil test for path clips ([`GpuContext::content_stencil`]) and [`SAMPLE_COUNT`]
//!   samples (MSAA; the renderer resolves the samples into the target).
//! - A texture to sample: bind group layout [`GpuContext::texture_layout`] (binding 0 is a
//!   `texture_2d<f32>`, binding 1 is a `sampler`), made with [`GpuContext::texture_bind_group`].
//! - Each kind implements [`GpuDraw`]. The renderer walks the scene in order. For each item it
//!   calls the push function of the module (its own API, for example
//!   `PathDraw::push_fill(&mut self, ctx, shape, paint) -> Range<u32>`), which adds the
//!   vertices to a list on the CPU and gives back the range for that item. Then the renderer
//!   calls [`GpuDraw::upload`] once, and in the render pass [`GpuDraw::draw`] with each range,
//!   in scene order. The renderer sets the scissor rect and the stencil reference before
//!   `draw`; a module must not change them.

use std::ops::Range;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, Sender};

/// The format of the target textures (offscreen and layers).
pub const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The samples of each pixel in the passes of the renderer (anti-aliasing of path edges, as
/// the CPU back end). The renderer resolves them into the target texture. WebGL2 and WebGPU
/// both have 4.
pub const SAMPLE_COUNT: u32 = 4;

/// The format of the stencil buffer for path clips. WebGL2 also has it.
pub const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// The WGSL of the viewport uniform (group 0). [`GpuContext::shader`] puts it in front of each
/// shader.
pub const VIEWPORT_WGSL: &str = "
struct Viewport { size: vec2<f32>, origin: vec2<f32> }
@group(0) @binding(0) var<uniform> viewport: Viewport;
fn to_clip(scene: vec2<f32>) -> vec4<f32> {
    let p = scene - viewport.origin;
    return vec4<f32>(p.x / viewport.size.x * 2.0 - 1.0, 1.0 - p.y / viewport.size.y * 2.0, 0.0, 1.0);
}
";

/// One kind of item on the GPU (images, paths, glyphs, shadows).
pub trait GpuDraw {
    /// Forgets the items of the frame before.
    fn begin_frame(&mut self);
    /// Sends the items of this frame to the GPU, after all pushes and before the pass.
    fn upload(&mut self, ctx: &GpuContext);
    /// Draws the items in `range` (a range that a push gave) in the pass. The target has the
    /// viewport of [`GpuContext::viewport_bind_group`] for its size; the renderer sets it.
    fn draw(&self, ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>);
}

/// The device, the queue and the objects that all pipelines share.
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub viewport_layout: wgpu::BindGroupLayout,
    pub texture_layout: wgpu::BindGroupLayout,
    pub nearest: wgpu::Sampler,
    pub linear: wgpu::Sampler,
    /// The usage of the attachments that live only in one pass (the samples and the stencil
    /// of a pass, which it clears and does not keep): transient where that saves memory. On
    /// the Apple TV HD the samples of each 1080p target took 33 MB, and the first frames of
    /// the journal waited 20 ms to get them.
    pub pass_attachment: wgpu::TextureUsages,
    uploads: Mutex<Uploads>,
    /// The thread of [`Self::submit_later`] (`None` before the first; `Err` where there is
    /// none: the web).
    submits: Mutex<Option<Result<Submits, ()>>>,
}

/// The submits that a thread makes for [`GpuContext::submit_later`]: on the Apple TV HD the
/// encode of the passes (`CommandEncoder::finish`) and the submit were half of each warm-up
/// step and of each drawn frame. Each write and submit of the queue waits for them first
/// ([`GpuContext::wait_for_submits`]), so the queue gets all in the same order; the next
/// surface texture waits only for the present of the last one
/// ([`GpuContext::wait_for_present`]: wgpu gives one surface texture at a time).
struct Submits {
    jobs: Sender<Job>,
    /// For each job when it is done: whether it presented a texture, and its time in ms.
    done: Receiver<(bool, f64)>,
    waiting: usize,
    presents: usize,
    /// The time in ms of the last job that is done.
    last_ms: f64,
}

struct Job {
    first: Option<wgpu::CommandBuffer>,
    encoder: wgpu::CommandEncoder,
    show: Option<wgpu::SurfaceTexture>,
}

impl Job {
    fn run(self, queue: &wgpu::Queue) -> bool {
        queue.submit(self.first.into_iter().chain([self.encoder.finish()]));
        self.show.map(|texture| queue.present(texture)).is_some()
    }
}

impl Submits {
    #[cfg(target_family = "wasm")]
    fn start(_: wgpu::Queue) -> Result<Self, ()> {
        Err(())
    }

    #[cfg(not(target_family = "wasm"))]
    fn start(queue: wgpu::Queue) -> Result<Self, ()> {
        let (jobs, todo) = mpsc::channel::<Job>();
        let (made, done) = mpsc::channel();
        std::thread::Builder::new()
            .name("gpu submits".to_owned())
            .spawn(move || {
                for job in todo {
                    let start = std::time::Instant::now();
                    let shown = job.run(&queue);
                    if made
                        .send((shown, start.elapsed().as_secs_f64() * 1e3))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|_| ())?;
        Ok(Self {
            jobs,
            done,
            waiting: 0,
            presents: 0,
            last_ms: 0.0,
        })
    }

    /// Counts the jobs that the thread did, with no wait.
    fn take_done(&mut self) {
        while let Ok(done) = self.done.try_recv() {
            self.count(done);
        }
    }

    fn count(&mut self, (shown, ms): (bool, f64)) {
        self.waiting -= 1;
        self.presents -= usize::from(shown);
        self.last_ms = ms;
    }

    /// Waits for the jobs until `left` gives true.
    fn wait_until(&mut self, left: fn(&Self) -> bool) {
        while !left(self) {
            let Ok(done) = self.done.recv() else {
                (self.waiting, self.presents) = (0, 0);
                return;
            };
            self.count(done);
        }
    }
}

/// The buffer and texture writes of the next frame. A `Queue::write_buffer` or
/// `Queue::write_texture` makes a new staging buffer at each call, and wgpu frees it in a
/// later submit: on the Apple TV HD each new and each freed buffer is a kernel call (a submit
/// took up to 24 ms). The belt keeps its staging buffers.
struct Uploads {
    belt: wgpu::util::StagingBelt,
    encoder: Option<wgpu::CommandEncoder>,
    /// The bytes of a write before the copy to the belt, kept for the next writes: the
    /// mapped memory of the belt is write-only.
    scratch: Vec<u8>,
}

/// The size of each staging buffer of [`Uploads::belt`]: more than the vertices of most frames.
const UPLOAD_CHUNK_BYTES: u64 = 256 * 1024;

/// The largest texture write that goes through [`Uploads::belt`]: a larger one makes a
/// staging buffer of its size, which the belt would keep. The ring picture of the play area
/// (352 × 352 RGBA, about 0.5 MB) goes each game tick.
const BELT_TEXTURE_BYTES: u64 = 1024 * 1024;

/// The viewport bind group of one target size.
pub struct Viewport {
    pub buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
    pub width: u32,
    pub height: u32,
}

impl GpuContext {
    #[must_use]
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let viewport_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewport"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = |label, filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                mag_filter: filter,
                min_filter: filter,
                ..Default::default()
            })
        };
        let nearest = sampler("nearest", wgpu::FilterMode::Nearest);
        let linear = sampler("linear", wgpu::FilterMode::Linear);
        let pass_attachment = if device.adapter_info().transient_saves_memory == Some(true) {
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TRANSIENT_ATTACHMENT
        } else {
            wgpu::TextureUsages::RENDER_ATTACHMENT
        };
        let uploads = Mutex::new(Uploads {
            belt: wgpu::util::StagingBelt::new(device.clone(), UPLOAD_CHUNK_BYTES),
            encoder: None,
            scratch: Vec::new(),
        });
        Self {
            device,
            queue,
            viewport_layout,
            texture_layout,
            nearest,
            linear,
            pass_attachment,
            uploads,
            submits: Mutex::new(None),
        }
    }

    /// Submits `first` and then `encoder`, and presents `show`, on a thread of its own where
    /// there is one: the next write or submit waits for it.
    pub fn submit_later(
        &self,
        first: Option<wgpu::CommandBuffer>,
        encoder: wgpu::CommandEncoder,
        show: Option<wgpu::SurfaceTexture>,
    ) {
        let job = Job {
            first,
            encoder,
            show,
        };
        let Ok(mut submits) = self.submits.lock() else {
            job.run(&self.queue);
            return;
        };
        let started = submits.get_or_insert_with(|| Submits::start(self.queue.clone()));
        let Ok(thread) = started else {
            drop(submits);
            job.run(&self.queue);
            return;
        };
        let presents = usize::from(job.show.is_some());
        match thread.jobs.send(job) {
            Ok(()) => {
                thread.waiting += 1;
                thread.presents += presents;
            }
            Err(mpsc::SendError(job)) => {
                *submits = Some(Err(()));
                drop(submits);
                job.run(&self.queue);
            }
        }
    }

    /// Whether the thread did all the submits of [`Self::submit_later`], the last one in less
    /// than `ms` (true with no thread).
    pub fn submits_fast(&self, ms: f64) -> bool {
        let Ok(mut submits) = self.submits.lock() else {
            return true;
        };
        let Some(Ok(thread)) = submits.as_mut() else {
            return true;
        };
        thread.take_done();
        thread.waiting == 0 && thread.last_ms < ms
    }

    /// Waits for the submits of [`Self::submit_later`].
    pub fn wait_for_submits(&self) {
        self.wait_until(|thread| thread.waiting == 0);
    }

    /// Waits for the presents of [`Self::submit_later`].
    pub fn wait_for_present(&self) {
        self.wait_until(|thread| thread.presents == 0);
    }

    fn wait_until(&self, left: fn(&Submits) -> bool) {
        if let Ok(mut submits) = self.submits.lock()
            && let Some(Ok(thread)) = submits.as_mut()
        {
            thread.wait_until(left);
        }
    }

    /// Submits `buffers`, after the submits of [`Self::submit_later`].
    pub fn submit(&self, buffers: impl IntoIterator<Item = wgpu::CommandBuffer>) {
        self.wait_for_submits();
        self.queue.submit(buffers);
    }

    /// Writes `bytes` into `buffer` from offset 0, as `Queue::write_buffer` does: the write
    /// comes before the commands of the next submit, which must start with
    /// [`Self::take_uploads`].
    pub fn write_buffer(&self, buffer: &wgpu::Buffer, bytes: &[u8]) {
        self.write_with(buffer, bytes.len(), |out| out.copy_from_slice(bytes));
    }

    /// As [`Self::write_buffer`], with `len` bytes that `fill` writes into place.
    fn write_with(&self, buffer: &wgpu::Buffer, len: usize, fill: impl FnOnce(&mut [u8])) {
        let size = wgpu::BufferSize::new(len as u64)
            .filter(|size| size.get().is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT));
        let (Some(size), Ok(mut uploads)) = (size, self.uploads.lock()) else {
            let mut bytes = vec![0; len];
            fill(&mut bytes);
            self.wait_for_submits();
            self.queue.write_buffer(buffer, 0, &bytes);
            return;
        };
        let Uploads {
            belt,
            encoder,
            scratch,
        } = &mut *uploads;
        let encoder = encoder.get_or_insert_with(|| {
            self.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("uploads"),
                })
        });
        scratch.clear();
        scratch.resize(len, 0);
        fill(scratch);
        belt.write_buffer(encoder, buffer, 0, size)
            .copy_from_slice(scratch);
    }

    /// Writes `data` into a texture, as `Queue::write_texture` does (with one layer): the
    /// write comes before the commands of the next submit, which must start with
    /// [`Self::take_uploads`].
    pub fn write_texture(
        &self,
        destination: wgpu::TexelCopyTextureInfo<'_>,
        data: &[u8],
        layout: wgpu::TexelCopyBufferLayout,
        size: wgpu::Extent3d,
    ) {
        let row = destination
            .texture
            .format()
            .block_copy_size(Some(destination.aspect))
            .map(|bytes| u64::from(bytes) * u64::from(size.width));
        let stride = layout.bytes_per_row.map(u64::from).or(row);
        let height = u64::from(size.height);
        let padded =
            row.map(|row| row.next_multiple_of(u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)));
        let end = row
            .zip(stride)
            .map(|(row, stride)| layout.offset + stride * height.saturating_sub(1) + row);
        let total = padded
            .map(|padded| padded * height)
            .and_then(wgpu::BufferSize::new)
            .filter(|total| total.get() <= BELT_TEXTURE_BYTES);
        let alignment = wgpu::BufferSize::new(u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
        let (
            Some(row),
            Some(stride),
            Some(padded),
            Some(total),
            Some(alignment),
            Some(end),
            Ok(mut uploads),
        ) = (
            row,
            stride,
            padded,
            total,
            alignment,
            end,
            self.uploads.lock(),
        )
        else {
            self.wait_for_submits();
            self.queue.write_texture(destination, data, layout, size);
            return;
        };
        if size.depth_or_array_layers != 1 || end > data.len() as u64 {
            self.wait_for_submits();
            self.queue.write_texture(destination, data, layout, size);
            return;
        }
        let Uploads {
            belt,
            encoder,
            scratch,
        } = &mut *uploads;
        let encoder = encoder.get_or_insert_with(|| {
            self.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("uploads"),
                })
        });
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the sizes fit in the data, a slice"
        )]
        let (row, stride, padded_bytes, offset) = (
            row as usize,
            stride as usize,
            padded as usize,
            layout.offset as usize,
        );
        scratch.clear();
        scratch.resize(padded_bytes * size.height as usize, 0);
        for (y, out) in scratch.chunks_exact_mut(padded_bytes).enumerate() {
            let start = offset + y * stride;
            out[..row].copy_from_slice(&data[start..start + row]);
        }
        let slice = belt.allocate(total, alignment);
        let Ok(mut view) = slice.get_mapped_range_mut() else {
            self.wait_for_submits();
            self.queue.write_texture(destination, data, layout, size);
            return;
        };
        view.copy_from_slice(scratch);
        drop(view);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a padded row of a texture side"
        )]
        let bytes_per_row = padded_bytes as u32;
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: slice.buffer(),
                layout: wgpu::TexelCopyBufferLayout {
                    offset: slice.offset(),
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(size.height),
                },
            },
            destination,
            size,
        );
    }

    /// The commands of the writes of [`Self::write_buffer`] since the last call. Submit them
    /// first; the belt takes its staging buffers back when the GPU is done with them.
    pub fn take_uploads(&self) -> Option<wgpu::CommandBuffer> {
        let mut uploads = self.uploads.lock().ok()?;
        let encoder = uploads.encoder.take()?;
        uploads.belt.finish_and_recall_on_submit(&encoder);
        Some(encoder.finish())
    }

    /// The encoder of the writes since the last [`Self::take_uploads`], to record more
    /// commands after them: one command buffer for a frame in place of two (on the Apple TV
    /// HD the set-up of each Metal command buffer was a part of each frame). Before its
    /// submit, give it to [`Self::end_uploads`].
    pub fn take_upload_encoder(&self) -> Option<wgpu::CommandEncoder> {
        self.uploads.lock().ok()?.encoder.take()
    }

    /// Ends the writes of an encoder of [`Self::take_upload_encoder`]: call it after
    /// [`Self::take_uploads`] of the same submit.
    pub fn end_uploads(&self, encoder: &wgpu::CommandEncoder) {
        if let Ok(mut uploads) = self.uploads.lock() {
            uploads.belt.finish_and_recall_on_submit(encoder);
        }
    }

    /// A viewport uniform for a target of `width × height` device pixels.
    #[must_use]
    pub fn viewport(&self, width: u32, height: u32) -> Viewport {
        self.viewport_at((0, 0), width, height)
    }

    /// A viewport uniform for a target of `width × height` device pixels that shows the
    /// scene from `origin`: scene point `origin` is the top left pixel of the target.
    #[must_use]
    pub fn viewport_at(&self, origin: (i32, i32), width: u32, height: u32) -> Viewport {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.write_viewport(&buffer, origin, width, height);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewport"),
            layout: &self.viewport_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Viewport {
            buffer,
            bind_group,
            width,
            height,
        }
    }

    /// Moves `viewport` so that scene point `origin` is the top left pixel of its target.
    pub fn place_viewport(&self, viewport: &Viewport, origin: (i32, i32)) {
        self.write_viewport(&viewport.buffer, origin, viewport.width, viewport.height);
    }

    fn write_viewport(&self, buffer: &wgpu::Buffer, origin: (i32, i32), width: u32, height: u32) {
        #[expect(clippy::cast_precision_loss, reason = "sizes are below 2^24")]
        let size = [
            width as f32,
            height as f32,
            origin.0 as f32,
            origin.1 as f32,
        ];
        self.write_buffer(buffer, &f32_bytes(&size));
    }

    /// A bind group for [`Self::texture_layout`].
    #[must_use]
    pub fn texture_bind_group(
        &self,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("texture"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// A shader module from WGSL, with [`VIEWPORT_WGSL`] in front.
    #[must_use]
    pub fn shader(&self, label: &str, source: &str) -> wgpu::ShaderModule {
        let source = format!("{VIEWPORT_WGSL}\n{source}");
        self.device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
    }

    /// The stencil state of all content pipelines: draw only where the stencil value is equal
    /// to the reference (0 with no path clip), and do not change the stencil.
    #[must_use]
    pub fn content_stencil() -> wgpu::DepthStencilState {
        let face = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Equal,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op: wgpu::StencilOperation::Keep,
        };
        wgpu::DepthStencilState {
            format: STENCIL_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState {
                front: face,
                back: face,
                read_mask: 0xff,
                write_mask: 0,
            },
            bias: wgpu::DepthBiasState::default(),
        }
    }

    /// A pipeline layout with the viewport as group 0 and `groups` after it.
    #[must_use]
    pub fn pipeline_layout(&self, groups: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
        let mut layouts = vec![Some(&self.viewport_layout)];
        layouts.extend(groups.iter().map(|layout| Some(*layout)));
        self.device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &layouts,
                immediate_size: 0,
            })
    }

    /// A content pipeline: entry points `vs` and `fs`, triangle list, premultiplied blending
    /// into [`TARGET_FORMAT`], the stencil of [`Self::content_stencil`].
    #[must_use]
    pub fn pipeline(
        &self,
        label: &str,
        module: &wgpu::ShaderModule,
        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
        groups: &[&wgpu::BindGroupLayout],
    ) -> wgpu::RenderPipeline {
        self.pipeline_with(
            label,
            module,
            buffers,
            groups,
            Self::content_stencil(),
            true,
        )
    }

    /// As [`Self::pipeline`], with a stencil state of your choice and color writes on or off
    /// (off for pipelines that write only the stencil). With a stencil, the pipeline draws
    /// into the passes of the renderer ([`SAMPLE_COUNT`] samples); with `None`, into a plain
    /// texture with one sample and no stencil.
    #[must_use]
    pub fn pipeline_with(
        &self,
        label: &str,
        module: &wgpu::ShaderModule,
        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
        groups: &[&wgpu::BindGroupLayout],
        stencil: impl Into<Option<wgpu::DepthStencilState>>,
        color: bool,
    ) -> wgpu::RenderPipeline {
        let layout = self.pipeline_layout(groups);
        let stencil = stencil.into();
        let count = if stencil.is_some() { SAMPLE_COUNT } else { 1 };
        let targets = [Some(wgpu::ColorTargetState {
            format: TARGET_FORMAT,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: if color {
                wgpu::ColorWrites::ALL
            } else {
                wgpu::ColorWrites::empty()
            },
        })];
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: stencil,
                multisample: wgpu::MultisampleState {
                    count,
                    ..wgpu::MultisampleState::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    /// Puts `bytes` in `buffer`: in the buffer that is there when it is large enough, else
    /// in a new buffer with room to grow. A phone pays much for a new buffer in each frame.
    pub fn write_vertices(&self, buffer: &mut Option<wgpu::Buffer>, label: &str, bytes: &[u8]) {
        self.write_vertices_with(buffer, label, bytes.len(), |out| {
            out.copy_from_slice(bytes);
        });
    }

    /// As [`Self::write_vertices`], with the little-endian bytes of `values`.
    pub fn write_vertex_floats(
        &self,
        buffer: &mut Option<wgpu::Buffer>,
        label: &str,
        values: &[f32],
    ) {
        self.write_vertices_with(buffer, label, values.len() * 4, |out| {
            for (bytes, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(values) {
                *bytes = value.to_le_bytes();
            }
        });
    }

    fn write_vertices_with(
        &self,
        buffer: &mut Option<wgpu::Buffer>,
        label: &str,
        len: usize,
        fill: impl FnOnce(&mut [u8]),
    ) {
        if len == 0 {
            return;
        }
        if buffer.as_ref().is_none_or(|old| old.size() < len as u64) {
            *buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: len.next_power_of_two() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = buffer {
            self.write_with(buffer, len, fill);
        }
    }
}

/// The bytes of `values` in little-endian order, for buffers.
#[must_use]
pub fn f32_bytes(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}
