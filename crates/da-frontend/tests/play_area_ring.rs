//! Checks of the play area ring with the original game files. They are not in the
//! repository, so these tests are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use std::path::Path;
use std::time::Duration;

use da_formats::GameData;
use da_formats::tile::TILE_SIZE;
use da_frontend::{Edge, Play, RING_SIZE};
use da_input::{Change, Device, KeyCode};

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// The checks of one frame. Returns the number of sides at a zone border.
fn check(play: &Play) -> usize {
    let view = play.play_area(false).unwrap();
    let ring = play.play_area_ring(false).unwrap();
    let picture = &ring.picture;
    assert_eq!((picture.width, picture.height), (RING_SIZE, RING_SIZE));
    let view_end = i32::try_from(RING_SIZE - TILE_SIZE).unwrap();
    let view_start = i32::try_from(TILE_SIZE).unwrap();
    // In an edge slide the zone that the hero left also shows, and the edges do not
    // describe its borders. The view in the ring puts the new zone at its place, not 1
    // pixel off as the original.
    let sliding = ring.zone.as_ref().is_some_and(|zone| {
        zone.old.is_some()
            || zone.left > view_start
            || zone.top > view_start
            || zone.right < view_end
            || zone.bottom < view_end
    });
    if sliding {
        return 0;
    }
    for (y, row) in view.rgba.chunks(view.width * 4).enumerate() {
        let start = ((y + TILE_SIZE) * RING_SIZE + TILE_SIZE) * 4;
        assert_eq!(row, &picture.rgba[start..start + row.len()], "view row {y}");
    }
    let Some(zone) = ring.zone else { return 0 };
    let shown = |x: usize, y: usize| picture.rgba[(y * RING_SIZE + x) * 4 + 3] == u8::MAX;
    let arrows = play.hud().arrows;
    let (middle, last) = (RING_SIZE / 2, RING_SIZE - 1);
    let sides = [
        (zone.edges.up, arrows.up, shown(middle, 0)),
        (zone.edges.down, arrows.down, shown(middle, last)),
        (zone.edges.left, arrows.left, shown(0, middle)),
        (zone.edges.right, arrows.right, shown(last, middle)),
    ];
    for (edge, arrow, outer_shown) in sides {
        match edge {
            Edge::ZoneContinues | Edge::NextZone => assert!(outer_shown, "{zone:?}"),
            // The arrows stay unlit in some zone kinds that have next zones, so only a
            // wall must agree with them.
            Edge::Wall => assert!(!arrow && !outer_shown, "{zone:?}"),
            Edge::Closed => assert!(!arrow && outer_shown, "{zone:?}"),
        }
    }
    sides
        .iter()
        .filter(|(edge, ..)| *edge != Edge::ZoneContinues)
        .count()
}

/// In the first new world, the hero walks to each side in turn, through zone changes and
/// edge slides. Out of a slide the ring keeps the play area as it is, a wall shows nothing
/// and agrees with the unlit arrow, and the other sides show pixels.
#[test]
#[ignore = "needs the original game files in binary/"]
fn while_the_hero_walks_the_ring_keeps_the_play_area_and_agrees_with_the_arrows() {
    let mut play = Play::new(load(), 0);
    play.start_world().unwrap();
    let step = Duration::from_millis(50);
    let mut time = Duration::ZERO;
    let mut borders = 0;
    for _ in 0..200 {
        time += step;
        play.advance_to(time);
    }
    let arrows = [
        KeyCode::ArrowLeft,
        KeyCode::ArrowUp,
        KeyCode::ArrowRight,
        KeyCode::ArrowDown,
    ];
    for arrow in arrows.into_iter().cycle().take(12) {
        play.key(Device::KEYBOARD, Some(arrow), None, Change::Down, time);
        for _ in 0..60 {
            time += step;
            play.advance_to(time);
            borders += check(&play);
        }
        play.key(Device::KEYBOARD, Some(arrow), None, Change::Up, time);
    }
    assert!(borders > 0, "the view never reached a zone border");
}
