//! The GPU renderer draws again only the damaged rect of a scene: the frame must be the
//! same as a frame that draws all of the scene.

use std::rc::Rc;
use std::time::Duration;

use da_input::{Change, Device, KeyCode};
use da_ui_model::layout::Viewport;
use da_ui_model::ui::{GameRing, HostRequest, Platform, Ui};
use da_ui_model::{Damage, IntRect};
use da_ui_rendering::fog::FogRenderer;
use da_ui_rendering::gpu::{GpuContext, GpuRenderer, Headless, headless};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{Renderer, Text};

fn renderer(text: &Rc<Text>, play: &da_frontend::Play) -> Option<GpuRenderer> {
    let Headless { device, queue, .. } =
        pollster::block_on(headless()).expect("the adapter gives a device")?;
    let mut gpu = GpuRenderer::new(GpuContext::new(device, queue));
    gpu.set_text(Rc::clone(text));
    gpu.set_device_pixel_ratio(3.0);
    let atlas = play.tile_indexes(64);
    gpu.set_tile_indexes(
        u32::try_from(atlas.width).expect("a width"),
        u32::try_from(atlas.height).expect("a height"),
        &atlas.pixels,
    );
    Some(gpu)
}

/// Walks the hero on a phone screen and draws each scene twice: with its damage, and all
/// of it. Gives the count of scenes that drew only a part.
fn walk(play: &mut da_frontend::Play, frames: u32) -> usize {
    let text = Rc::new(Text::new());
    let (Some(mut part), Some(mut all)) = (renderer(&text, play), renderer(&text, play)) else {
        println!("no wgpu adapter: the damage test is skipped");
        return 0;
    };
    let mut ui = Ui::new(
        Platform::Web {
            name: "iPhone".to_owned(),
        },
        Box::new(Painter::new(Rc::clone(&text))),
    );
    ui.set_fine_pointer(false);
    ui.set_ring_steps(true);
    ui.set_viewport(Viewport::new(440.0, 796.0, 3.0));
    let mut fog: Option<FogRenderer> = None;
    let mut time = Duration::ZERO;
    let mut partial = 0;
    let keys = [
        KeyCode::ArrowDown,
        KeyCode::ArrowRight,
        KeyCode::ArrowUp,
        KeyCode::ArrowLeft,
    ];
    for (turn, key) in keys.iter().cycle().take(4).enumerate() {
        play.key(Device::KEYBOARD, Some(*key), None, Change::Down, time);
        for frame in 0..frames {
            time += Duration::from_micros(16_667);
            let out = ui.frame(play, time);
            if out.requests.contains(&HostRequest::UploadGamePicture)
                && let (Some(canvas), Some(GameRing::Steps(tiles))) =
                    (ui.play_canvas(), ui.take_game_ring())
            {
                if fog.as_ref().is_none_or(|fog| *fog.canvas() != canvas) {
                    fog = FogRenderer::new(canvas);
                }
                let fog = fog.as_ref().expect("a fog canvas");
                for gpu in [&mut part, &mut all] {
                    assert!(gpu.draw_fog_tiles(ui.game_view_texture(), fog.masks(), &tiles));
                }
            }
            let Some(scene) = &out.scene else { continue };
            let full = Damage::full(scene.width, scene.height);
            if out.damage.rects() != [IntRect::new(0, 0, scene.width, scene.height)] {
                partial += 1;
            }
            part.render(scene, &out.damage)
                .expect("a frame of the damage");
            all.render(scene, &full).expect("a full frame");
            let (got, want) = (part.read_pixels(), all.read_pixels());
            assert!(
                got == want,
                "turn {turn} frame {frame}: the damaged frame differs from the full frame"
            );
        }
        play.key(Device::KEYBOARD, Some(*key), None, Change::Up, time);
    }
    partial
}

#[test]
fn a_frame_of_the_damage_is_the_full_frame() {
    let mut play = da_frontend::Play::new(da_engine::test_game::game(), 0);
    play.start(0).expect("a start");
    let partial = walk(&mut play, 30);
    println!("{partial} scenes drew a part");
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_frame_of_the_damage_is_the_full_frame_in_the_original_game() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    let game = da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_"))
        .expect("the game data");
    let mut play = da_frontend::Play::new(game, 0);
    play.start_world().expect("a world");
    let partial = walk(&mut play, 90);
    println!("{partial} scenes drew a part");
    assert!(partial > 10, "most scenes draw a part");
}
