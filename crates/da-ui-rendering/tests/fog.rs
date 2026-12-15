//! The play area with each ring style, drawn on the CPU (`da_ui_rendering::fog`).
//!
//! The golden pictures use a ring picture that the tests make, so the golden files have no
//! art of the original game. The tests with the original game files (in `binary/`, not in
//! the repository) check rules and write the pictures to the temporary folder of Cargo
//! (`target/tmp/fog-*.png`) for a person to look at; with no files they write a message and
//! pass.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use da_ui_model::fog::{
    BlockedTiles, Edge, Picture, PlayAreaRing, PlayCanvas, RingEdges, RingStyle, RingZone,
    outside_view, ring_regions,
};
use da_ui_rendering::fog::FogRenderer;
use tiny_skia::Pixmap;

use common::check_golden;

const SIDE: usize = 352;
const TILE: usize = 32;
const VIEW: i32 = 288;

/// A test ring picture: each tile has its own color, with a light diagonal line in it.
/// `shown` tells which pixels show something; the others are transparent, or black when
/// `black` tells so.
fn picture(shown: impl Fn(usize, usize) -> bool, black: impl Fn(usize, usize) -> bool) -> Picture {
    let mut rgba = vec![0; SIDE * SIDE * 4];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = (y * SIDE + x) * 4;
            let (tx, ty) = (x / TILE, y / TILE);
            let pixel = if black(x, y) {
                [0, 0, 0, 255]
            } else if !shown(x, y) {
                [0; 4]
            } else if x % TILE == y % TILE {
                [240, 240, 200, 255]
            } else {
                let byte = |value: usize| u8::try_from(value % 256).unwrap();
                [
                    byte(40 + tx * 19),
                    byte(60 + ty * 17),
                    byte(200 - (tx + ty) * 7),
                    255,
                ]
            };
            rgba[at..at + 4].copy_from_slice(&pixel);
        }
    }
    Picture {
        width: SIDE,
        height: SIDE,
        rgba,
    }
}

fn in_view(x: usize, y: usize) -> bool {
    (TILE..SIDE - TILE).contains(&x) && (TILE..SIDE - TILE).contains(&y)
}

fn edges(up: Edge, down: Edge, left: Edge, right: Edge) -> RingEdges {
    RingEdges {
        up,
        down,
        left,
        right,
    }
}

fn zone(left: i32, top: i32, right: i32, bottom: i32, edges: RingEdges) -> RingZone {
    RingZone {
        left,
        top,
        right,
        bottom,
        edges,
        blocked: BlockedTiles::default(),
        old: None,
    }
}

/// A square canvas with a ring of `ring` device px and `block` device px per game px.
fn canvas(ring: i32, block: i32) -> PlayCanvas {
    let size = VIEW * block + 2 * ring;
    PlayCanvas::new(size, size, ring, ring, block, 1.0)
}

fn draw(canvas: PlayCanvas, ring: &PlayAreaRing) -> Pixmap {
    let pixmap = FogRenderer::new(canvas).expect("a canvas").draw(ring);
    check_view(&canvas, ring, &pixmap);
    pixmap
}

/// The 9 × 9 rule: the pixels of the clear view are the pixels of the game picture at the
/// integer scale.
fn check_view(canvas: &PlayCanvas, ring: &PlayAreaRing, pixmap: &Pixmap) {
    let block = canvas.block;
    let width = pixmap.width();
    for y in 0..VIEW * block {
        for x in 0..VIEW * block {
            let (cx, cy) = (canvas.view.x + x, canvas.view.y + y);
            let got = pixmap.pixels()[usize::try_from(cy).unwrap()
                * usize::try_from(width).unwrap()
                + usize::try_from(cx).unwrap()];
            let (gx, gy) = (
                usize::try_from(x / block).unwrap() + TILE,
                usize::try_from(y / block).unwrap() + TILE,
            );
            let at = (gy * SIDE + gx) * 4;
            let want = &ring.picture.rgba[at..at + 4];
            assert_eq!(
                [got.red(), got.green(), got.blue(), got.alpha()],
                want,
                "view pixel ({x}, {y}) is not the game pixel ({gx}, {gy})"
            );
        }
    }
}

fn all_continue() -> RingEdges {
    edges(
        Edge::ZoneContinues,
        Edge::ZoneContinues,
        Edge::ZoneContinues,
        Edge::ZoneContinues,
    )
}

/// The zone goes on all around: fog on all sides.
fn zone_continues() -> PlayAreaRing {
    PlayAreaRing {
        picture: picture(|_, _| true, |_, _| false),
        zone: Some(zone(-100, -100, 500, 500, all_continue())),
        style: RingStyle::Fog,
        border_lines: false,
    }
}

/// A wall on top, a next zone on the left, and the zone goes on to the right and down. The
/// top-left corner of the ring is a fake corner tile.
fn walls_and_next_zone() -> PlayAreaRing {
    PlayAreaRing {
        picture: picture(|_, y| y >= TILE, |_, _| false),
        zone: Some(zone(
            32,
            32,
            600,
            600,
            edges(
                Edge::Wall,
                Edge::ZoneContinues,
                Edge::NextZone,
                Edge::ZoneContinues,
            ),
        )),
        style: RingStyle::Fog,
        border_lines: false,
    }
}

/// A room of 9 × 9 tiles: black bars on all sides.
fn small_room() -> PlayAreaRing {
    PlayAreaRing {
        picture: picture(in_view, |x, y| !in_view(x, y)),
        zone: Some(zone(
            32,
            32,
            320,
            320,
            edges(Edge::Closed, Edge::Closed, Edge::Closed, Edge::Closed),
        )),
        style: RingStyle::Fog,
        border_lines: false,
    }
}

/// A room larger than the view: black bars on the left and on top, and the room goes on
/// under the fog to the right and down (answer 30).
fn large_room() -> PlayAreaRing {
    let inside = |x: usize, y: usize| x >= TILE && y >= TILE;
    PlayAreaRing {
        picture: picture(inside, move |x, y| !inside(x, y)),
        zone: Some(zone(
            32,
            32,
            640,
            640,
            edges(
                Edge::Closed,
                Edge::ZoneContinues,
                Edge::Closed,
                Edge::ZoneContinues,
            ),
        )),
        style: RingStyle::Fog,
        border_lines: false,
    }
}

/// Zone kinds 9, 13 and 14: an opaque black ring, no fog, no walls (answer 29).
fn black_bars() -> PlayAreaRing {
    PlayAreaRing {
        picture: picture(in_view, |x, y| !in_view(x, y)),
        zone: None,
        style: RingStyle::BlackBars,
        border_lines: false,
    }
}

/// A frame of a door zone change: the ring is opaque black, and so are the outer tiles of
/// the view in this frame (answer 28).
fn door_change() -> PlayAreaRing {
    let inner = |x: usize, y: usize| {
        (2 * TILE..SIDE - 2 * TILE).contains(&x) && (2 * TILE..SIDE - 2 * TILE).contains(&y)
    };
    PlayAreaRing {
        picture: picture(inner, move |x, y| !inner(x, y)),
        zone: None,
        style: RingStyle::ZoneChange,
        border_lines: false,
    }
}

/// The world map and the start-up image: nothing in the ring.
fn empty() -> PlayAreaRing {
    PlayAreaRing {
        picture: picture(in_view, |_, _| false),
        zone: None,
        style: RingStyle::Empty,
        border_lines: false,
    }
}

#[test]
fn fog_where_the_zone_continues() {
    check_golden(
        "fog-zone-continues",
        &draw(canvas(32, 1), &zone_continues()),
    );
}

#[test]
fn fog_with_a_wall_a_next_zone_and_a_cut_ring() {
    // A ring of 45 device px at 2 device px per game px: the canvas cuts the outer block.
    check_golden(
        "fog-walls-next-zone",
        &draw(canvas(45, 2), &walls_and_next_zone()),
    );
}

#[test]
fn the_debug_border_line_dashes_the_fog_of_a_next_zone() {
    let ring = PlayAreaRing {
        border_lines: true,
        ..walls_and_next_zone()
    };
    check_golden(
        "fog-walls-next-zone-border-line",
        &draw(canvas(45, 2), &ring),
    );
}

#[test]
fn black_bars_around_a_small_room() {
    check_golden("fog-room-small", &draw(canvas(32, 1), &small_room()));
}

#[test]
fn black_bars_and_fog_around_a_large_room() {
    check_golden("fog-room-large", &draw(canvas(32, 1), &large_room()));
}

#[test]
fn black_bars_of_zone_kinds_9_13_and_14() {
    check_golden("fog-black-bars", &draw(canvas(32, 1), &black_bars()));
}

#[test]
fn an_opaque_ring_at_a_door_change() {
    check_golden("fog-door-change", &draw(canvas(32, 1), &door_change()));
}

#[test]
fn nothing_in_the_ring_of_the_map_and_the_start_up_image() {
    let ring = empty();
    let pixmap = draw(canvas(32, 1), &ring);
    let canvas = canvas(32, 1);
    for (index, pixel) in pixmap.pixels().iter().enumerate() {
        let (x, y) = (index % 352, index / 352);
        if !in_view(x, y) {
            assert_eq!(pixel.alpha(), 0, "ring pixel ({x}, {y})");
        }
    }
    assert_eq!(canvas.width, 352);
}

/// The 9 × 9 rule on each style and on canvases of other sizes and scales.
#[test]
fn the_clear_view_is_the_game_picture_at_the_integer_scale() {
    let rings = [
        zone_continues(),
        walls_and_next_zone(),
        small_room(),
        large_room(),
        black_bars(),
        door_change(),
        empty(),
    ];
    for (ring_width, block) in [(16, 1), (64, 2), (50, 3), (96, 3)] {
        for ring in &rings {
            draw(canvas(ring_width, block), ring);
        }
    }
    // A canvas that is not square: the layout can cut the ring more on one side.
    let canvas = PlayCanvas::new(2 * 40 + 576, 30 + 50 + 576, 40, 30, 2, 2.0);
    for ring in &rings {
        draw(canvas, ring);
    }
}

#[test]
fn walls_and_black_bars_cover_the_ring_after_the_zone_border() {
    let canvas = canvas(64, 2);
    let wall_ring = walls_and_next_zone();
    let pixmap = draw(canvas, &wall_ring);
    let zone = wall_ring.zone.unwrap();
    let regions = ring_regions(&zone, canvas.ring_origin(), 2, canvas.width, canvas.height);
    let wall = regions.walls[0];
    let pixel = |x: i32, y: i32| {
        let p = pixmap.pixels()[usize::try_from(y * canvas.width + x).unwrap()];
        [p.red(), p.green(), p.blue(), p.alpha()]
    };
    assert_eq!(pixel(2, 2)[3], 255, "the wall is opaque");
    assert_eq!(
        pixel(2, wall.border - 1),
        [0x12, 0x0F, 0x0B, 255],
        "the shadow at the border"
    );
    let room = small_room();
    let pixmap = draw(canvas, &room);
    let regions = ring_regions(
        &room.zone.unwrap(),
        canvas.ring_origin(),
        2,
        canvas.width,
        canvas.height,
    );
    for bar in regions.closed {
        for part in outside_view(bar.rect, canvas.view) {
            let (x, y) = (part.x, part.y);
            let p = pixmap.pixels()[usize::try_from(y * canvas.width + x).unwrap()];
            assert_eq!(
                [p.red(), p.green(), p.blue(), p.alpha()],
                [0, 0, 0, 255],
                "black bar at ({x}, {y})"
            );
        }
    }
}

// The tests below use the original game files.

fn game_files() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    if root.join("desktop.da_").exists() && root.join("deskadv.ex_").exists() {
        Some(root)
    } else {
        eprintln!("skipped: the original game files are not in binary/");
        None
    }
}

fn load(root: &Path) -> da_formats::GameData {
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// A game that starts in `zone`, and the rings of each step of 50 ms, for 5 s.
fn rings_after_start(game: da_formats::GameData, zone: u16) -> Vec<PlayAreaRing> {
    let mut play = da_frontend::Play::new(game, 0);
    play.start(zone).expect("a start in the zone");
    (1..=100)
        .map(|step| {
            play.advance_to(Duration::from_millis(50) * step);
            play.play_area_ring(false).expect("a ring")
        })
        .collect()
}

/// Draws `ring` on a canvas with a ring of 48 device px at 2 device px per game px, checks the
/// 9 × 9 rule, and writes the picture to the temporary folder of Cargo.
fn draw_real(name: &str, ring: &PlayAreaRing) -> (PlayCanvas, Pixmap) {
    let canvas = canvas(48, 2);
    let pixmap = draw(canvas, ring);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fog-{name}.png"));
    pixmap.save_png(&path).expect("a preview picture");
    eprintln!("wrote {}", path.display());
    (canvas, pixmap)
}

fn ring_is(pixmap: &Pixmap, canvas: &PlayCanvas, check: impl Fn([u8; 4]) -> bool) -> bool {
    let view = canvas.view_rect();
    pixmap.pixels().iter().enumerate().all(|(index, p)| {
        let x = i32::try_from(index).unwrap() % canvas.width;
        let y = i32::try_from(index).unwrap() / canvas.width;
        let inside = x >= view.x && x < view.x + VIEW * 2 && y >= view.y && y < view.y + VIEW * 2;
        inside || check([p.red(), p.green(), p.blue(), p.alpha()])
    })
}

#[test]
fn original_special_zones_9_13_and_14_have_black_bars() {
    let Some(root) = game_files() else { return };
    for zone in [86, 208, 209] {
        let game = load(&root);
        let kind = game.zones[usize::from(zone)].kind;
        let rings = rings_after_start(game, zone);
        let ring = rings.last().expect("a ring");
        assert_eq!(
            ring.style,
            RingStyle::BlackBars,
            "zone {zone} of kind {kind}"
        );
        let (canvas, pixmap) = draw_real(&format!("black-bars-{zone}"), ring);
        assert!(
            ring_is(&pixmap, &canvas, |p| p == [0, 0, 0, 255]),
            "zone {zone}: black ring"
        );
    }
}

#[test]
fn original_door_change_has_an_opaque_black_ring() {
    let Some(root) = game_files() else { return };
    let game = load(&root);
    let rings = rings_after_start(game, 120);
    let ring = rings
        .iter()
        .find(|ring| ring.style == RingStyle::ZoneChange)
        .expect("a frame of the zone change");
    let (canvas, pixmap) = draw_real("door-change", ring);
    assert!(
        ring_is(&pixmap, &canvas, |p| p == [0, 0, 0, 255]),
        "black ring"
    );
}

#[test]
fn original_room_has_black_bars_and_no_walls() {
    let Some(root) = game_files() else { return };
    let game = load(&root);
    let small_room = game
        .zones
        .iter()
        .position(|zone| zone.kind == 8 && zone.width == 9 && zone.height == 9)
        .expect("a room of 9 × 9 tiles");
    let rings = rings_after_start(game, u16::try_from(small_room).unwrap());
    let ring = rings.last().expect("a ring");
    assert_eq!(ring.style, RingStyle::Fog);
    let zone = ring.zone.expect("a zone");
    assert_eq!(
        zone.edges,
        edges(Edge::Closed, Edge::Closed, Edge::Closed, Edge::Closed)
    );
    let (canvas, pixmap) = draw_real("room", ring);
    assert!(
        ring_is(&pixmap, &canvas, |p| p == [0, 0, 0, 255]),
        "black bars all around"
    );
}

/// A game that starts in a zone has no world, so a border of the zone that the view reaches
/// is a wall. Zone 17 (18 × 18 tiles): the start view is at its left border.
#[test]
fn original_zone_with_no_world_has_walls() {
    let Some(root) = game_files() else { return };
    let ring = rings_after_start(load(&root), 17).pop().expect("a ring");
    assert_eq!(ring.style, RingStyle::Fog);
    assert_eq!(ring.zone.expect("a zone").edges.left, Edge::Wall);
    let (canvas, pixmap) = draw_real("walls", &ring);
    let regions = ring_regions(
        &ring.zone.unwrap(),
        canvas.ring_origin(),
        2,
        canvas.width,
        canvas.height,
    );
    for wall in regions.walls {
        for part in outside_view(wall.rect, canvas.view) {
            for y in part.y..part.y + part.height.cast_signed() {
                for x in part.x..part.x + part.width.cast_signed() {
                    let p = pixmap.pixels()[usize::try_from(y * canvas.width + x).unwrap()];
                    assert_eq!(p.alpha(), 255, "an opaque wall at ({x}, {y})");
                }
            }
        }
    }
}

#[test]
fn original_first_world_zone_has_fog() {
    let Some(root) = game_files() else { return };
    let mut play = da_frontend::Play::new(load(&root), 0);
    play.start_world().expect("a world");
    let mut ring = None;
    for step in 1..=100 {
        play.advance_to(Duration::from_millis(50) * step);
        ring = Some(play.play_area_ring(false).expect("a ring"));
    }
    let ring = ring.expect("a ring");
    assert_eq!(ring.style, RingStyle::Fog);
    let (canvas, pixmap) = draw_real("world-start", &ring);
    // The fog changes the ring: most ring pixels are not the pixels of the game.
    let (origin_x, origin_y) = canvas.ring_origin();
    let (mut ring_pixels, mut changed) = (0, 0);
    for (index, p) in pixmap.pixels().iter().enumerate() {
        let x = i32::try_from(index).unwrap() % canvas.width;
        let y = i32::try_from(index).unwrap() / canvas.width;
        let view = canvas.view_rect();
        if x >= view.x && x < view.x + VIEW * 2 && y >= view.y && y < view.y + VIEW * 2 {
            continue;
        }
        let game_x = usize::try_from((x - origin_x).div_euclid(2)).unwrap();
        let game_y = usize::try_from((y - origin_y).div_euclid(2)).unwrap();
        let at = (game_y * SIDE + game_x) * 4;
        ring_pixels += 1;
        if [p.red(), p.green(), p.blue(), p.alpha()] != ring.picture.rgba[at..at + 4] {
            changed += 1;
        }
    }
    assert!(
        changed * 2 > ring_pixels,
        "the fog shows over the ring: {changed} of {ring_pixels}"
    );
}

/// The texture keeps the blocks out of the view while the ring there stays the same: the
/// blocks of each texture are still the blocks of its ring.
#[test]
fn the_texture_makes_the_ring_again_only_when_it_changes() {
    let mut fog = FogRenderer::new(canvas(50, 3)).expect("a canvas");
    let mut ring = zone_continues();
    let mut check = |ring: &PlayAreaRing| {
        let texture = fog.texture(ring).expect("a texture");
        assert_eq!(
            texture.rgba,
            fog.blocks(ring).data(),
            "the blocks of the ring"
        );
        texture.rgba
    };
    check(&ring);
    // A new view: a game tick that moves only what the view shows.
    let center = ((TILE + 100) * SIDE + TILE + 100) * 4;
    ring.picture.rgba[center..center + 4].copy_from_slice(&[255, 0, 0, 255]);
    let before = check(&ring);
    // A change out of the view, next to it, where the fog shows the ring in color.
    let out = ((TILE + 5) * SIDE + TILE - 1) * 4;
    ring.picture.rgba[out..out + 4].copy_from_slice(&[0, 0, 255, 255]);
    assert_ne!(check(&ring), before, "the change shows in the fog");
}

/// The fog shader makes the blocks of the CPU: each channel at most 2 of 255 apart (the
/// shader rounds once at the end, the CPU after each step).
#[test]
fn the_fog_shader_makes_the_blocks_of_the_cpu() {
    use da_ui_model::{Damage, DrawItem, Image, IntRect, Part, PartId, Scene, TextureId};
    use da_ui_rendering::gpu::{GpuContext, GpuRenderer, Headless, headless};
    use da_ui_rendering::{CpuRenderer, Renderer};

    let Some(Headless { device, queue, .. }) =
        pollster::block_on(headless()).expect("the adapter gives a device")
    else {
        println!("no wgpu adapter: the fog shader test is skipped");
        return;
    };
    let mut gpu = GpuRenderer::new(GpuContext::new(device, queue));
    let id = TextureId::GameView { frame: 1 };
    for (name, ring) in [
        ("zone continues", zone_continues()),
        ("walls and next zone", walls_and_next_zone()),
        ("small room", small_room()),
        ("large room", large_room()),
        ("black bars", black_bars()),
        ("door change", door_change()),
        ("empty", empty()),
    ] {
        let mut fog = FogRenderer::new(canvas(50, 3)).expect("a canvas");
        let grid = fog.masks().grid;
        let (width, height) = (grid.columns.cast_unsigned(), grid.rows.cast_unsigned());
        assert!(
            gpu.draw_fog(id, fog.masks(), &ring),
            "{name}: the shader draws"
        );
        let mut cpu = CpuRenderer::new();
        cpu.set_texture(id, fog.texture(&ring).expect("a texture"));
        let rect = IntRect::new(0, 0, width, height);
        let scene = Scene {
            width,
            height,
            parts: vec![Part {
                id: PartId(1),
                bounds: rect,
                items: vec![DrawItem::Image(Image {
                    texture: id,
                    source: rect,
                    dest: rect,
                    rotation_deg: 0.0,
                    opacity: 255,
                })],
            }],
        };
        let damage = Damage::full(width, height);
        cpu.render(&scene, &damage).expect("the CPU draws");
        gpu.render(&scene, &damage).expect("the GPU draws");
        let want = cpu.frame().expect("a CPU frame").data().to_vec();
        let got = gpu.read_pixels().expect("the GPU frame");
        let worst = want
            .iter()
            .zip(&got)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        assert!(worst <= 2, "{name}: a channel is {worst} apart");
    }
}

/// The blocks that the GPU renderer has in the slot of `id`, read back.
fn read_blocks(
    gpu: &mut da_ui_rendering::gpu::GpuRenderer,
    id: da_ui_model::TextureId,
    width: u32,
    height: u32,
) -> Vec<u8> {
    use da_ui_model::{Damage, DrawItem, Image, IntRect, Part, PartId, Scene};
    use da_ui_rendering::Renderer;

    let rect = IntRect::new(0, 0, width, height);
    let scene = Scene {
        width,
        height,
        parts: vec![Part {
            id: PartId(1),
            bounds: rect,
            items: vec![DrawItem::Image(Image {
                texture: id,
                source: rect,
                dest: rect,
                rotation_deg: 0.0,
                opacity: 255,
            })],
        }],
    };
    gpu.render(&scene, &Damage::full(width, height))
        .expect("the GPU draws");
    gpu.read_pixels().expect("the GPU frame")
}

/// The GPU draws the ring of `play` from its steps as the CPU ring picture, pixel for pixel.
fn check_tiles_on_gpu(
    gpu: &mut da_ui_rendering::gpu::GpuRenderer,
    play: &da_frontend::Play,
    what: &str,
) {
    let id = da_ui_model::TextureId::GameView { frame: 1 };
    let fog = FogRenderer::new(canvas(50, 3)).expect("a canvas");
    let grid = fog.masks().grid;
    let (width, height) = (grid.columns.cast_unsigned(), grid.rows.cast_unsigned());
    let ring = play.play_area_ring(false).expect("a ring");
    assert!(gpu.draw_fog(id, fog.masks(), &ring), "{what}: the picture");
    let want = read_blocks(gpu, id, width, height);
    let tiles = play.play_area_tiles().expect("the steps");
    assert!(
        gpu.draw_fog_tiles(id, fog.masks(), &tiles),
        "{what}: the steps"
    );
    let got = read_blocks(gpu, id, width, height);
    let differ = want.iter().zip(&got).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{what}: channels that differ");
}

/// A GPU renderer with the tile atlas of `play`, or `None` with no adapter.
fn gpu_with_atlas(play: &da_frontend::Play) -> Option<da_ui_rendering::gpu::GpuRenderer> {
    use da_ui_rendering::gpu::{GpuContext, GpuRenderer, Headless, headless};

    let Headless { device, queue, .. } =
        pollster::block_on(headless()).expect("the adapter gives a device")?;
    let mut gpu = GpuRenderer::new(GpuContext::new(device, queue));
    let atlas = play.tile_indexes(64);
    assert!(
        atlas.width <= 2048 && atlas.height <= 2048,
        "the atlas fits"
    );
    gpu.set_tile_indexes(
        u32::try_from(atlas.width).expect("a width"),
        u32::try_from(atlas.height).expect("a height"),
        &atlas.pixels,
    );
    Some(gpu)
}

#[test]
fn the_gpu_draws_the_ring_steps_as_the_cpu_picture() {
    use da_formats::tile::Tile;

    for kind in [0, 9, 13, 14, da_engine::ROOM_KIND] {
        let mut game = da_engine::test_game::game();
        game.tiles.resize_with(200, || Tile {
            flags: 0,
            pixels: Box::new(std::array::from_fn(|at| u8::try_from(at % 7).unwrap_or(0))),
        });
        game.zones[0].kind = kind;
        let mut play = da_frontend::Play::new(game, 0);
        play.start(0).expect("a start");
        for step in 1..=100 {
            play.advance_to(Duration::from_millis(50) * step);
        }
        let Some(mut gpu) = gpu_with_atlas(&play) else {
            println!("no wgpu adapter: the ring steps test is skipped");
            return;
        };
        check_tiles_on_gpu(&mut gpu, &play, &format!("kind {kind}"));
    }
}

/// The GPU draws the ring steps of each frame of a walk through some zones of the original
/// game as the CPU ring picture.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_gpu_draws_the_ring_steps_of_a_walk() {
    use da_input::{Change, Device, KeyCode};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    let game = da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_"))
        .expect("the game data");
    let mut play = da_frontend::Play::new(game, 0);
    play.start_world().expect("a world");
    let Some(mut gpu) = gpu_with_atlas(&play) else {
        println!("no wgpu adapter: the ring steps test is skipped");
        return;
    };
    let mut time = Duration::ZERO;
    let keys = [
        KeyCode::ArrowDown,
        KeyCode::ArrowRight,
        KeyCode::ArrowUp,
        KeyCode::ArrowLeft,
    ];
    for (turn, key) in keys.iter().cycle().take(8).enumerate() {
        play.key(Device::KEYBOARD, Some(*key), None, Change::Down, time);
        for frame in 0..120 {
            time += Duration::from_millis(16);
            play.advance_to(time);
            if frame % 3 == 0 {
                check_tiles_on_gpu(&mut gpu, &play, &format!("turn {turn} frame {frame}"));
            }
        }
        play.key(Device::KEYBOARD, Some(*key), None, Change::Up, time);
    }
}

/// The walls of the scene (a line pattern that a back end draws, `wall_items`) look as the
/// walls of the CPU fog (`FogRenderer::walls`): the same stripes, shadow and no-entry mark.
/// The phase of the stripes can differ (the pattern starts at the screen origin), so the
/// scene is compared at the horizontal shift that matches best. The renderer can stretch the
/// period a little to repeat, and smooths edges in another way: a few pixels differ.
#[test]
fn the_walls_of_the_scene_look_as_the_walls_of_the_cpu_fog() {
    use da_ui_model::{Damage, IntRect, Part, PartId, Scene};
    use da_ui_rendering::Renderer;
    let canvas = canvas(64, 2);
    let ring = walls_and_next_zone();
    let zone = ring.zone;
    let cpu = FogRenderer::new(canvas)
        .expect("a canvas")
        .walls(ring.style, zone)
        .expect("walls");
    let walls = da_ui_model::fog::ring_walls(&canvas, ring.style, zone);
    let (width, height) = (canvas.width.cast_unsigned(), canvas.height.cast_unsigned());
    let scene = Scene {
        parts: vec![Part {
            id: PartId(1),
            bounds: IntRect::new(0, 0, width, height),
            items: da_ui_model::fog::wall_items(&canvas, (0, 0), &walls),
        }],
        ..Scene::new(width, height)
    };
    let mut renderer = da_ui_rendering::CpuRenderer::new();
    renderer
        .render(&scene, &Damage::full(width, height))
        .expect("the scene is valid");
    let drawn = renderer.frame().expect("a frame").clone();
    let pixel = |pixmap: &Pixmap, x: u32, y: u32| {
        let p = pixmap.pixels()[usize::try_from(y * width + x).unwrap()];
        [p.red(), p.green(), p.blue(), p.alpha()]
    };
    // (pixels that differ, wall pixels) with the scene moved by `shift` px.
    let compare = |shift: u32| {
        let (mut far, mut walled) = (0_u32, 0_u32);
        for y in 0..height {
            for x in 0..width - shift {
                let a = pixel(&cpu, x, y);
                if a[3] == 0 {
                    continue;
                }
                walled += 1;
                let b = pixel(&drawn, x + shift, y);
                if a.iter().zip(b).any(|(&a, b)| a.abs_diff(b) > 12) {
                    far += 1;
                }
            }
        }
        (far, walled)
    };
    let (far, walled) = (0..40).map(compare).min_by_key(|&(far, _)| far).unwrap();
    assert!(walled > 1000, "{walled} wall pixels");
    assert!(far * 50 < walled, "{far} of {walled} wall pixels differ");
}
