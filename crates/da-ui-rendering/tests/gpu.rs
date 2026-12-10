//! Phase 0 test of the GPU stack: `wgpu` with no surface clears a small texture and reads it
//! back. With no adapter (for example CI on Linux with no GPU), the test prints a note and passes.

use da_ui_rendering::gpu::{Headless, headless};

const SIZE: u32 = 8;
const BYTES_PER_PIXEL: u32 = 4;

#[test]
fn a_cleared_texture_reads_back_with_the_clear_color() {
    let Some(Headless {
        adapter,
        device,
        queue,
    }) = pollster::block_on(headless()).expect("the adapter gives a device")
    else {
        println!("no wgpu adapter: GPU test skipped");
        return;
    };
    println!("wgpu adapter: {} ({:?})", adapter.name, adapter.backend);

    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("clear target"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    // A copy to a buffer needs rows of a multiple of `COPY_BYTES_PER_ROW_ALIGNMENT` bytes.
    let bytes_per_row =
        (SIZE * BYTES_PER_PIXEL).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(bytes_per_row * SIZE),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: 1.0,
                    g: 0.0,
                    b: 1.0,
                    a: 1.0,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..wgpu::RenderPassDescriptor::default()
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);

    readback.map_async(wgpu::MapMode::Read, .., |result| {
        result.expect("the readback buffer maps");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the GPU finishes the work");
    let data = readback.get_mapped_range(..).expect("the buffer is mapped");
    for row in data.chunks_exact(bytes_per_row as usize) {
        for pixel in row[..(SIZE * BYTES_PER_PIXEL) as usize].as_chunks::<4>().0 {
            assert_eq!(*pixel, [0xff, 0x00, 0xff, 0xff]);
        }
    }
}
