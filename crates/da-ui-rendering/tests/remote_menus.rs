//! The menus of the Siri Remote on the TV layout: a renderer that gets the warm-ups and
//! the damage of each frame (as the host) must draw the same frames as one that draws
//! each scene whole, with no kept pictures. The band over the blur of the items list took
//! the viewport of the frame under it, and the blur drew at the place of the band.

use std::rc::Rc;
use std::time::Duration;

use da_frontend::{Action as PlayAction, Play};
use da_input::{Change, Device, Transition};
use da_ui_model::Damage;
use da_ui_model::input::InputEvent;
use da_ui_model::input::gamepad_ids::{RemoteKind, SIRI_REMOTE_ID};
use da_ui_model::layout::Viewport;
use da_ui_model::ui::{GameRing, HostRequest, Platform, Ui};
use da_ui_rendering::fog::FogRenderer;
use da_ui_rendering::gpu::{GpuContext, GpuRenderer, Headless, headless};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{Renderer, Text};

/// W3C standard slots of the remote: the press, Back, D-pad down.
const PRESS: usize = 0;
const BACK: usize = 9;
const DOWN: usize = 13;

fn renderer(text: &Rc<Text>, play: &Play) -> Option<GpuRenderer> {
    let Headless { device, queue, .. } =
        pollster::block_on(headless()).expect("the adapter gives a device")?;
    let mut gpu = GpuRenderer::new(GpuContext::new(device, queue));
    gpu.set_text(Rc::clone(text));
    let atlas = play.tile_indexes(64);
    gpu.set_tile_indexes(
        u32::try_from(atlas.width).expect("a width"),
        u32::try_from(atlas.height).expect("a height"),
        &atlas.pixels,
    );
    Some(gpu)
}

fn remote(buttons: &[usize]) -> InputEvent {
    let mut pressed = vec![0.0; 17];
    for &button in buttons {
        pressed[button] = 1.0;
    }
    InputEvent::Gamepad {
        index: 0,
        id: SIRI_REMOTE_ID.to_owned(),
        buttons: pressed,
        axes: vec![0.0; 4],
    }
}

/// The most pixels that can differ: an edge pixel of the items panel differs also with no
/// kept picture, level or band (1 pixel on 2026-12-25).
const EDGE_PIXELS: usize = 16;

/// The box and the count of the pixels that differ by more than 2 in a channel, when more
/// than [`EDGE_PIXELS`] do.
fn difference(got: &[u8], want: &[u8], width: usize) -> Option<(usize, [usize; 4])> {
    let mut count = 0;
    let mut bounds = [usize::MAX, usize::MAX, 0, 0];
    for (index, (a, b)) in got.chunks(4).zip(want.chunks(4)).enumerate() {
        if a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 2) {
            count += 1;
            let (x, y) = (index % width, index / width);
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
    }
    (count > EDGE_PIXELS).then_some((count, bounds))
}

#[test]
fn the_items_menu_of_the_remote_draws_as_a_whole_scene() {
    let mut play = Play::new(da_engine::test_game::game(), 0);
    play.start(0).expect("a start");
    for change in [Change::Down, Change::Up] {
        play.input(Transition {
            device: Device::program(9),
            action: PlayAction::TestItems,
            change,
            time: Duration::ZERO,
        });
    }
    let text = Rc::new(Text::new());
    let (Some(mut kept), Some(mut reference)) = (renderer(&text, &play), renderer(&text, &play))
    else {
        println!("no wgpu adapter: the test is skipped");
        return;
    };
    let mut ui = Ui::new(Platform::TvOs, Box::new(Painter::new(Rc::clone(&text))));
    ui.set_viewport(Viewport::new(1920.0, 1080.0, 1.0));
    ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
    let mut fog: Option<FogRenderer> = None;
    let mut time = Duration::ZERO;
    let mut failures = Vec::new();
    for (step, button) in [
        None,
        Some(BACK),
        Some(DOWN),
        Some(PRESS),
        Some(DOWN),
        Some(DOWN),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(button) = button {
            ui.event(&mut play, remote(&[button]), time);
            ui.event(&mut play, remote(&[]), time + Duration::from_millis(1));
        }
        for frame in 0..60 {
            time += Duration::from_millis(20);
            let out = ui.frame(&mut play, time);
            if out.requests.contains(&HostRequest::UploadGamePicture)
                && let (Some(canvas), Some(GameRing::Steps(tiles))) =
                    (ui.play_canvas(), ui.take_game_ring())
            {
                if fog.as_ref().is_none_or(|fog| *fog.canvas() != canvas) {
                    fog = FogRenderer::new(canvas);
                }
                let fog = fog.as_ref().expect("a fog canvas");
                for gpu in [&mut kept, &mut reference] {
                    assert!(gpu.draw_fog_tiles(ui.game_view_texture(), fog.masks(), &tiles));
                }
            }
            if let Some(warm) = &out.warm {
                kept.warm(warm);
            }
            let Some(scene) = &out.scene else {
                if out.warm.is_none() {
                    kept.warm_step();
                }
                continue;
            };
            kept.render(scene, &out.damage).expect("a frame");
            reference
                .render(scene, &Damage::full(scene.width, scene.height))
                .expect("a full frame");
            let width = usize::try_from(scene.width).expect("a width");
            if let Some((count, bounds)) = difference(
                &kept.read_pixels().expect("the pixels"),
                &reference.read_pixels().expect("the pixels"),
                width,
            ) {
                failures.push(format!(
                    "step {step} frame {frame}: {count} pixels differ in {bounds:?} ({:?})",
                    ui.screens()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
