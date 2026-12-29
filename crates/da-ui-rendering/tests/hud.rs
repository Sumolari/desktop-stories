//! The game screen with the HUD (`da_ui_model::hud`), drawn on the CPU at the six sizes of the
//! HUD review for each input (keyboard, mouse, gamepad, touch) with a fixed fake state and the
//! real prompts of each input, compared with golden pictures.
//!
//! The pictures of the game are fakes that the test makes (no art of the original game). With
//! `DA_UI_SIDE_BY_SIDE=1`, the test also writes each picture next to the closest reference
//! screenshot of the deleted JS UI into `docs/ui-rework/reference/side-by-side/`, for a check
//! by eye (answer 52).

mod common;

use std::path::PathBuf;
use std::rc::Rc;

use da_frontend::{BindingTable, ItemKind, KeyStyle, UiAction};
use da_ui_model::fog::{
    BlockedTiles, Edge, Picture, PlayAreaRing, PlayCanvas, RingEdges, RingStyle, RingZone,
};
use da_ui_model::hud::{self, BubbleState, HudItem, HudState, TILES_PER_ROW};
use da_ui_model::input::detect::InputKind;
use da_ui_model::input::gamepad_ids::PadFamily;
use da_ui_model::input::prompts::{action_prompt, legend_items};
use da_ui_model::layout::{Insets, LayoutKind, Viewport, compute_layout, title_rule};
use da_ui_model::skin::Skin;
use da_ui_model::theme::FontRole;
use da_ui_model::{Damage, DrawItem, IntRect, Scene, TextMeasure, TextureId};
use da_ui_rendering::fog::FogRenderer;
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text, Texture};
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

use common::check_golden;

const RING_SIDE: usize = 352;
const TILE: usize = 32;

/// A ring picture: a checker of green and sand tiles with a darker diagonal in each tile.
fn ring_picture() -> Picture {
    let mut rgba = vec![0; RING_SIDE * RING_SIDE * 4];
    for y in 0..RING_SIDE {
        for x in 0..RING_SIDE {
            let at = (y * RING_SIDE + x) * 4;
            let dark = (x / TILE + y / TILE).is_multiple_of(2);
            let mut pixel = if dark {
                [0x4F, 0x6B, 0x2C, 255]
            } else {
                [0xC9, 0xA3, 0x5A, 255]
            };
            if x % TILE == y % TILE {
                pixel = [0x2A, 0x1D, 0x10, 255];
            }
            rgba[at..at + 4].copy_from_slice(&pixel);
        }
    }
    Picture {
        width: RING_SIDE,
        height: RING_SIDE,
        rgba,
    }
}

fn ring() -> PlayAreaRing {
    PlayAreaRing {
        picture: ring_picture(),
        zone: Some(RingZone {
            left: -100,
            top: -100,
            right: 500,
            bottom: 500,
            edges: RingEdges {
                up: Edge::ZoneContinues,
                down: Edge::ZoneContinues,
                left: Edge::ZoneContinues,
                right: Edge::ZoneContinues,
            },
            blocked: BlockedTiles::default(),
            old: None,
        }),
        style: RingStyle::Fog,
        border_lines: false,
    }
}

/// The tile atlas: each tile is a colored diamond on a clear ground.
fn tiles() -> Texture {
    let columns = TILES_PER_ROW as usize;
    let rows = 9;
    let (width, height) = (columns * TILE, rows * TILE);
    let mut rgba = vec![0; width * height * 4];
    for tile in 0..columns * rows {
        #[expect(clippy::cast_possible_truncation, reason = "tile numbers are small")]
        let shade = (tile * 37 % 200) as u8;
        let (left, top) = ((tile % columns) * TILE, (tile / columns) * TILE);
        for y in 0..TILE {
            for x in 0..TILE {
                if x.abs_diff(16) + y.abs_diff(16) > 13 {
                    continue;
                }
                let at = ((top + y) * width + left + x) * 4;
                let edge = x.abs_diff(16) + y.abs_diff(16) > 11;
                let pixel = if edge {
                    [0x2A, 0x1D, 0x10, 255]
                } else {
                    [255 - shade, 80 + shade / 2, shade, 255]
                };
                rgba[at..at + 4].copy_from_slice(&pixel);
            }
        }
    }
    Texture::new(
        u32::try_from(width).unwrap(),
        u32::try_from(height).unwrap(),
        rgba,
    )
    .expect("the atlas size")
}

fn texture_of(pixmap: &Pixmap) -> Texture {
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let c = pixel.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Texture::new(pixmap.width(), pixmap.height(), rgba).expect("the picture size")
}

fn journal_art() -> Texture {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/art/journal.png");
    texture_of(&Pixmap::load_png(path).expect("the journal art"))
}

/// The HUD state of the fixture, with the real prompts of `input` for the default controls
/// (key names, Xbox gamepad symbols).
fn state(input: InputKind) -> HudState {
    state_for(input, PadFamily::Xbox)
}

/// The fixed state with the prompts of a pad of `family`.
fn state_for(input: InputKind, family: PadFamily) -> HudState {
    let item = |tile, name: &str, kind| HudItem {
        tile,
        name: name.to_owned(),
        kind,
    };
    let table = BindingTable::default();
    let key_style = KeyStyle::Names;
    let prompt = |action| action_prompt(&table, action, input, family, key_style);
    let names = [
        "Whip",
        "Locket",
        "Map fragment",
        "Ancient key with a very long name",
        "Torch",
        "Rope",
        "Shovel",
        "Gold coin",
        "Medicine",
        "Old letter",
    ];
    HudState {
        game_frame: 0,
        health_level: 1,
        health_points: 35,
        map_tile: 443,
        weapon: Some(item(510, "Whip", ItemKind::Weapon)),
        items: names
            .iter()
            .zip(510..)
            .map(|(name, tile)| item(tile, name, ItemKind::Other))
            .collect(),
        selected: Some(2),
        input,
        legend: legend_items(input, &table, family, key_style),
        item_prompts: hud::ItemPrompts {
            previous: prompt(UiAction::PreviousItem),
            next: prompt(UiAction::NextItem),
            use_item: prompt(UiAction::UseItem),
        },
        map_prompt: prompt(UiAction::Map),
        journal_prompt: prompt(UiAction::Journal),
        continue_prompt: prompt(UiAction::Interact),
        map_available: true,
        paused: false,
        bubble: Some(BubbleState {
            text: "You found the AMULET of the old temple! Bring it to the village before \
                   the night comes."
                .into(),
            anchor_x: 150,
            anchor_y: 130,
            scroll: 0,
            last_scroll: 0,
        }),
        debug_zone: None,
        title_art: Some(da_ui_model::hud::title_logo::ART),
        ..HudState::default()
    }
}

/// Draws the game screen of `viewport` on the CPU.
fn draw(viewport: Viewport, input: InputKind) -> Pixmap {
    draw_state(viewport, &state(input))
}

/// Draws the game screen of `viewport` with `state` on the CPU.
fn draw_state(viewport: Viewport, state: &HudState) -> Pixmap {
    draw_layout(&compute_layout(viewport), state)
}

/// Draws the game screen of `layout` with `state` on the CPU.
fn draw_layout(layout: &da_ui_model::layout::Layout, state: &HudState) -> Pixmap {
    let viewport = layout.viewport;
    assert!(layout.is_supported(), "{viewport:?}");
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    let dpr = viewport.dpr as f32;
    let text = Rc::new(Text::new());
    text.set_device_pixel_ratio(dpr);
    let painter = Painter::new(Rc::clone(&text));
    let canvas = PlayCanvas::from_layout(layout).expect("a play canvas");
    let mut fog = FogRenderer::new(canvas).expect("a fog renderer");
    let ring = ring();
    let walls = da_ui_model::fog::ring_walls(&canvas, ring.style, ring.zone);
    let state = HudState {
        game_walls: (!walls.is_empty()).then_some(da_ui_model::fog::GameWalls { walls }),
        ..state.clone()
    };
    let mut out = hud::build(&state, layout, &painter);
    viewport.skin.paint(&mut out.parts);
    let mut renderer = CpuRenderer::new();
    renderer.set_device_pixel_ratio(dpr);
    renderer.set_text(Rc::clone(&text));
    renderer.set_texture(
        TextureId::GameView { frame: 0 },
        fog.texture(&ring).expect("a play-area texture"),
    );
    renderer.set_texture(TextureId::Tiles, tiles());
    renderer.set_texture(TextureId::Art, journal_art());
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "screen sizes"
    )]
    let (width, height) = (
        (viewport.width * viewport.dpr).round() as u32,
        (viewport.height * viewport.dpr).round() as u32,
    );
    let scene = Scene {
        width,
        height,
        parts: out.parts,
    };
    renderer
        .render(&scene, &Damage::full(width, height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame").clone()
}

/// With `DA_UI_SIDE_BY_SIDE=1`: the reference screenshot on the left, the Rust picture on the
/// right, into the internal folder `docs/ui-rework/reference/side-by-side/`.
fn side_by_side(name: &str, reference: &str, pixels: &Pixmap) {
    if !std::env::var("DA_UI_SIDE_BY_SIDE").is_ok_and(|value| value == "1") {
        return;
    }
    let docs: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "docs",
        "ui-rework",
        "reference",
    ]
    .iter()
    .collect();
    let left = Pixmap::load_png(docs.join("hud").join(reference)).expect("the reference");
    let gap = 16;
    let size = IntSize::from_wh(
        left.width() + gap + pixels.width(),
        left.height().max(pixels.height()),
    )
    .expect("a size");
    let mut out = Pixmap::new(size.width(), size.height()).expect("a pixmap");
    out.fill(tiny_skia::Color::WHITE);
    out.draw_pixmap(
        0,
        0,
        left.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    #[expect(clippy::cast_possible_wrap, reason = "a screenshot width")]
    let x = (left.width() + gap) as i32;
    out.draw_pixmap(
        x,
        0,
        pixels.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    let folder = docs.join("side-by-side");
    std::fs::create_dir_all(&folder).expect("the folder");
    out.save_png(folder.join(format!("{name}.png")))
        .expect("the side-by-side picture");
}

/// The viewport of a review size for `input`: touch sets the touch flag of the layout.
fn viewport(width: f64, height: f64, dpr: f64, input: InputKind) -> Viewport {
    Viewport::new(width, height, dpr).with_touch(input == InputKind::Touch)
}

/// One golden test for each review size and input. The first three names are the names of
/// the goldens before the review; the other names are `hud-<w>x<h>-<input>`.
macro_rules! hud_goldens {
    ($($test:ident: $width:literal x $height:literal @ $dpr:literal, $input:ident => $name:literal $(, $reference:literal)?;)*) => {$(
        #[test]
        fn $test() {
            let pixels = draw(viewport($width, $height, $dpr, InputKind::$input), InputKind::$input);
            check_golden($name, &pixels);
            $(side_by_side($name, $reference, &pixels);)?
        }
    )*};
}

hud_goldens! {
    hud_1440x900_keyboard: 1440.0 x 900.0 @ 1.0, Keyboard => "hud-1440x900", "c-1440-bubble.png";
    hud_1440x900_mouse: 1440.0 x 900.0 @ 1.0, Mouse => "hud-1440x900-mouse";
    hud_1440x900_gamepad: 1440.0 x 900.0 @ 1.0, Gamepad => "hud-1440x900-gamepad";
    hud_1440x900_touch: 1440.0 x 900.0 @ 1.0, Touch => "hud-1440x900-touch";
    hud_1366x638_keyboard: 1366.0 x 638.0 @ 1.0, Keyboard => "hud-1366x638-keyboard";
    hud_1366x638_mouse: 1366.0 x 638.0 @ 1.0, Mouse => "hud-1366x638-mouse";
    hud_1366x638_gamepad: 1366.0 x 638.0 @ 1.0, Gamepad => "hud-1366x638-gamepad";
    hud_1366x638_touch: 1366.0 x 638.0 @ 1.0, Touch => "hud-1366x638-touch";
    hud_820x1180_keyboard: 820.0 x 1180.0 @ 2.0, Keyboard => "hud-820x1180-keyboard";
    hud_820x1180_mouse: 820.0 x 1180.0 @ 2.0, Mouse => "hud-820x1180-mouse";
    hud_820x1180_gamepad: 820.0 x 1180.0 @ 2.0, Gamepad => "hud-820x1180-gamepad";
    hud_820x1180_touch: 820.0 x 1180.0 @ 2.0, Touch => "hud-820x1180-touch";
    hud_390x844_keyboard: 390.0 x 844.0 @ 3.0, Keyboard => "hud-390x844-keyboard";
    hud_390x844_mouse: 390.0 x 844.0 @ 3.0, Mouse => "hud-390x844-mouse";
    hud_390x844_gamepad: 390.0 x 844.0 @ 3.0, Gamepad => "hud-390x844-gamepad";
    hud_390x844_touch: 390.0 x 844.0 @ 3.0, Touch => "hud-1170x2532", "390x844.png";
    hud_844x390_keyboard: 844.0 x 390.0 @ 3.0, Keyboard => "hud-844x390-keyboard";
    hud_844x390_mouse: 844.0 x 390.0 @ 3.0, Mouse => "hud-844x390-mouse";
    hud_844x390_gamepad: 844.0 x 390.0 @ 3.0, Gamepad => "hud-844x390-gamepad";
    hud_844x390_touch: 844.0 x 390.0 @ 3.0, Touch => "hud-844x390-touch";
    hud_692x384_keyboard: 692.0 x 384.0 @ 1.0, Keyboard => "hud-692x384-keyboard";
    hud_692x384_mouse: 692.0 x 384.0 @ 1.0, Mouse => "hud-692x384", "1366x638.png";
    hud_692x384_gamepad: 692.0 x 384.0 @ 1.0, Gamepad => "hud-692x384-gamepad";
    hud_692x384_touch: 692.0 x 384.0 @ 1.0, Touch => "hud-692x384-touch";
}

/// An Apple TV at 1080p with the tvOS safe area (60 points at the top and bottom, 80 at the
/// sides; Apple layout guidelines).
fn apple_tv() -> Viewport {
    Viewport::new(1920.0, 1080.0, 1.0)
        .with_tv(true)
        .with_safe_area(Insets {
            top: 60.0,
            right: 80.0,
            bottom: 60.0,
            left: 80.0,
        })
}

#[test]
fn the_tv_layout_has_one_sidebar_and_96_point_tiles() {
    let layout = compute_layout(apple_tv());
    assert_eq!(layout.kind, LayoutKind::TvRails);
    assert_eq!(layout.tile.map(|tile| tile.device), Some(96));
    let rects = &layout.rects;
    assert!(rects.title.is_none());
    assert!(rects.map_button.is_none() && rects.journal_button.is_none());
    let (health, inventory, legend, view) = (
        rects.health.expect("health"),
        rects.inventory.expect("inventory"),
        rects.legend.expect("legend"),
        rects.view.expect("view"),
    );
    assert!(health.x > view.right() && (inventory.x - health.x).abs() < 0.5);
    assert!((health.y - view.y).abs() < 0.5 && inventory.y > health.bottom());
    assert!(legend.y > inventory.bottom());
    assert!(
        (legend.bottom() - view.bottom()).abs() < 0.5,
        "the legend is at the bottom"
    );
    let safe = apple_tv().safe_box();
    for part in [health, inventory, legend] {
        assert!(part.is_inside(safe), "{part:?} in the safe area");
    }
}

/// Without the title art of the host, the title block shows the game name as text (a
/// program for another game with no logo).
#[test]
fn hud_title_as_text() {
    let state = HudState {
        title_art: None,
        ..state(InputKind::Mouse)
    };
    for (name, viewport) in [
        ("hud-title-text-1440x900", Viewport::new(1440.0, 900.0, 1.0)),
        (
            "hud-title-text-390x844",
            Viewport::new(390.0, 844.0, 3.0).with_touch(true),
        ),
    ] {
        check_golden(name, &draw_state(viewport, &state));
    }
}

#[test]
fn hud_tv_siri_remote() {
    let state = state_for(InputKind::Gamepad, PadFamily::SiriRemote);
    check_golden("hud-tv-1920x1080-remote", &draw_state(apple_tv(), &state));
}

/// A selected weapon shows in the weapon box with the way to equip it: the use prompt with
/// a gamepad, a drag with a mouse.
#[test]
fn hud_selected_weapon_1440x900() {
    for (input, name) in [
        (InputKind::Gamepad, "hud-selected-weapon-gamepad-1440x900"),
        (InputKind::Mouse, "hud-selected-weapon-mouse-1440x900"),
    ] {
        let mut state = HudState {
            bubble: None,
            ..state(input)
        };
        state.items[2] = HudItem {
            tile: 512,
            name: "Knife".to_owned(),
            kind: ItemKind::Weapon,
        };
        check_golden(
            name,
            &draw_state(viewport(1440.0, 900.0, 1.0, input), &state),
        );
    }
}

/// Push mode of the remote is on: the selected-item panel says so.
#[test]
fn hud_tv_push_mode() {
    let state = HudState {
        push_mode: true,
        bubble: None,
        ..state_for(InputKind::Gamepad, PadFamily::SiriRemote)
    };
    check_golden("hud-tv-1920x1080-push", &draw_state(apple_tv(), &state));
}

#[test]
fn hud_tv_siri_remote_first_generation() {
    let state = state_for(InputKind::Gamepad, PadFamily::SiriRemoteTouch);
    check_golden(
        "hud-tv-1920x1080-remote-touch",
        &draw_state(apple_tv(), &state),
    );
}

/// The review sizes: width, height and DPR.
const REVIEW_SIZES: [(f64, f64, f64); 6] = [
    (1440.0, 900.0, 1.0),
    (1366.0, 638.0, 1.0),
    (820.0, 1180.0, 2.0),
    (390.0, 844.0, 3.0),
    (844.0, 390.0, 3.0),
    (692.0, 384.0, 1.0),
];

const INPUTS: [InputKind; 4] = [
    InputKind::Keyboard,
    InputKind::Mouse,
    InputKind::Gamepad,
    InputKind::Touch,
];

/// The heights of the size sweep of [`title_is_never_cut`]: the smallest landscape height,
/// the heights of small phones on their side, and the heights of small phones upright.
const SWEEP_HEIGHTS: [f64; 9] = [
    384.0, 390.0, 414.0, 480.0, 568.0, 640.0, 667.0, 780.0, 844.0,
];

/// The logo with the name of the game is never cut or covered (answer A13): at each review
/// size, and at each supported size of a sweep from 320 px wide up (all inputs, DPR 1 and 3,
/// with and without the Paused pill), it is inside the title block, clear of the sound and
/// Options buttons, and at least [`LOGO_MIN_HEIGHT`] CSS px high.
#[test]
fn title_is_never_cut() {
    let sweep = (320_u16..=1100).step_by(10).flat_map(|width| {
        SWEEP_HEIGHTS
            .into_iter()
            .flat_map(move |height| [1.0, 3.0].map(|dpr| (f64::from(width), height, dpr)))
    });
    let inside = |inner: IntRect, outer: IntRect| {
        inner.x >= outer.x
            && inner.y >= outer.y
            && i64::from(inner.x) + i64::from(inner.width)
                <= i64::from(outer.x) + i64::from(outer.width)
            && i64::from(inner.y) + i64::from(inner.height)
                <= i64::from(outer.y) + i64::from(outer.height)
    };
    let mut checked = 0;
    let mut smallest = f64::MAX;
    for (width, height, dpr) in REVIEW_SIZES.into_iter().chain(sweep) {
        let text = Rc::new(Text::new());
        #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
        text.set_device_pixel_ratio(dpr as f32);
        let painter = Painter::new(Rc::clone(&text));
        for input in INPUTS {
            let layout = compute_layout(viewport(width, height, dpr, input));
            if !layout.is_supported() {
                continue;
            }
            for paused in [false, true] {
                let out = hud::build(
                    &HudState {
                        paused,
                        ..state(input)
                    },
                    &layout,
                    &painter,
                );
                let block = out
                    .a11y
                    .iter()
                    .find(|node| node.id == hud::widget_id::TITLE_BLOCK)
                    .expect("a title block");
                let bounds = |id| {
                    block
                        .children
                        .iter()
                        .find(|node| node.id == id)
                        .and_then(|node| node.bounds)
                        .expect("a title item with bounds")
                };
                let logo = bounds(hud::widget_id::TITLE);
                let at = format!("{width} × {height} @ {dpr} {input:?} paused {paused}");
                assert!(
                    inside(logo, block.bounds.expect("block bounds")),
                    "{at}: the logo is out of the block"
                );
                for button in [hud::widget_id::SOUND, hud::widget_id::OPTIONS] {
                    assert!(
                        !logo.intersects(&bounds(button)),
                        "{at}: the logo covers a button"
                    );
                }
                smallest = smallest.min(f64::from(logo.height) / (dpr * layout.scale));
                checked += 1;
            }
        }
    }
    assert!(checked > 1000, "{checked} supported sizes");
    assert!(
        smallest >= LOGO_MIN_HEIGHT,
        "the smallest logo is {smallest} CSS px high"
    );
}

/// The smallest height of the logo in the title block, in CSS px.
const LOGO_MIN_HEIGHT: f64 = 20.0;

/// The name fits in the text widths that the layout keeps for it in the title block, and
/// the Options label widths are the widths of the fonts.
#[test]
fn title_widths_of_the_layout_match_the_fonts() {
    let text = Text::new();
    let em =
        |words: &str, role: FontRole| f64::from(text.width(words, &role.style(100.0, 1.0))) / 100.0;
    let name = em("DESKTOP STORIES", FontRole::Title);
    let long_line = em("DESKTOP", FontRole::Title);
    assert!(name <= title_rule::NAME_EM, "name {name} em");
    assert!(
        long_line <= title_rule::LONG_LINE_EM,
        "long line {long_line} em"
    );
    for language in da_i18n::Language::ALL {
        let label = FontRole::Button.case(da_i18n::text_in(language, "hud-options"));
        let options = em(&label, FontRole::Button);
        assert!(
            (options - title_rule::options_em(language)).abs() < 0.01,
            "{language:?}: options {options} em"
        );
    }
}

/// At 390 × 844 with touch, the whole use hint (tap, "Use", the picture and the name) fits on
/// its line with the real fonts.
#[test]
fn the_whole_use_hint_fits_at_390_by_844_touch() {
    let (width, height, dpr) = (390.0, 844.0, 3.0);
    let layout = compute_layout(viewport(width, height, dpr, InputKind::Touch));
    let text = Rc::new(Text::new());
    #[expect(clippy::cast_possible_truncation, reason = "a device pixel ratio")]
    text.set_device_pixel_ratio(dpr as f32);
    let painter = Painter::new(Rc::clone(&text));
    let out = hud::build(&state(InputKind::Touch), &layout, &painter);
    let prompt = out
        .parts
        .iter()
        .find(|part| part.id == hud::part_id::ITEM_PROMPT)
        .expect("an item prompt part");
    let texts: Vec<_> = prompt
        .items
        .iter()
        .filter_map(|item| match item {
            DrawItem::Text(line) => Some(line.spans[0].text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["Use", "MAP FRAGMENT"]);
    assert!(
        prompt
            .items
            .iter()
            .any(|item| matches!(item, DrawItem::Image(_))),
        "the item picture"
    );
}

/// An item mention in the speech bubble: the picture of the item, then its name in the bold
/// text font on the gold band, as a word in capitals.
#[test]
fn hud_bubble_with_an_item_mention_1440x900() {
    use da_ui_model::mention::{self, Mention};
    let name_of = |_| "Espejo Azteca".to_owned();
    let placeholder = Mention::new(Some(510), name_of);
    let text = format!(
        "He oído que los nazis han encontrado un viejo {} con poderes mágicos. Busque el \
         AMULETO antes que ellos.",
        mention::PLACEHOLDER
    );
    let mut state = state(InputKind::Keyboard);
    state.bubble.as_mut().expect("a bubble").text =
        mention::mark(&text, Some(&placeholder), &|_| None, &[]);
    check_golden(
        "hud-bubble-mention-1440x900",
        &draw_state(Viewport::new(1440.0, 900.0, 1.0), &state),
    );
}

/// *Yoda Stories*: the logo on two lines and the speech as a hologram, above and below the
/// speaker, with a person and the light round the journal button, and with an item and more
/// lines than fit.
#[test]
fn hud_yoda_speech() {
    use da_ui_model::mention::{self, Mention};
    let speech = |input, text: &str, anchor_y, last_scroll| HudState {
        bubble: Some(BubbleState {
            text: text.to_owned(),
            anchor_x: 150,
            anchor_y,
            scroll: 0,
            last_scroll,
        }),
        ..state(input)
    };
    let item = Mention::new(Some(510), |_| "Sensor Pack".to_owned());
    let long = mention::mark(
        &format!(
            "The droid took my {}, and WITHOUT it the gate stays closed. {}",
            mention::PLACEHOLDER,
            "Look for the droid in the canyon to the north of this town. ".repeat(4)
        ),
        Some(&item),
        &|_| None,
        &[],
    );
    let people = [da_frontend::WrittenNames {
        tile: 510,
        names: vec!["K7BO".to_owned()],
        not_in: Vec::new(),
    }];
    let person = mention::mark(
        "I will keep the HEAD of K7BO for you.",
        None,
        &|_| None,
        &people,
    );
    let size = |width, height, dpr| Viewport::new(width, height, dpr).with_skin(Skin::DeepSpace);
    for (name, viewport, state) in [
        (
            "hud-yoda-speech-person-1440x900",
            size(1440.0, 900.0, 1.0),
            HudState {
                hover: Some(hud::widget_id::JOURNAL_BUTTON),
                ..speech(InputKind::Mouse, &person, 150, 0)
            },
        ),
        (
            "hud-yoda-speech-1440x900",
            size(1440.0, 900.0, 1.0),
            speech(InputKind::Keyboard, "I can't let you in!", 150, 0),
        ),
        (
            "hud-yoda-speech-below-692x384",
            size(692.0, 384.0, 2.0),
            speech(InputKind::Gamepad, "I can't let you in!", 20, 0),
        ),
        (
            "hud-yoda-speech-long-390x844",
            size(390.0, 844.0, 3.0).with_touch(true),
            speech(InputKind::Touch, &long, 260, 4),
        ),
    ] {
        check_golden(name, &draw_state(viewport, &state));
    }
}

/// A phone in landscape with a gamepad (`layout::phone_pad_layout`): an iPhone 16 Pro Max with
/// the bars of Safari; the safe-area insets are a guess.
#[test]
fn hud_956x400_phone_gamepad() {
    let viewport = Viewport::new(956.0, 400.0, 3.0).with_safe_area(Insets {
        top: 0.0,
        right: 62.0,
        bottom: 21.0,
        left: 62.0,
    });
    let layout = da_ui_model::layout::phone_pad_layout(viewport);
    let pixels = draw_layout(&layout, &state(InputKind::Gamepad));
    check_golden("hud-956x400-phone-gamepad", &pixels);
}

/// A phone upright with a gamepad: the touch layout of Safari on an iPhone 16 Pro Max
/// (440 × 796, the `?debug` box) with no touch controls; the inventory goes down to the
/// legend line at the bottom.
#[test]
fn hud_440x796_phone_gamepad() {
    let mut layout = compute_layout(Viewport::new(440.0, 796.0, 3.0).with_touch(true));
    layout.hide_touch_controls(false);
    let pixels = draw_layout(&layout, &state(InputKind::Gamepad));
    check_golden("hud-440x796-phone-gamepad", &pixels);
}

/// The same phones with a keyboard: in portrait the legend has two lines (the walk keys in an
/// inverted T); in landscape the left column is too low for it, so it shows no legend.
#[test]
fn hud_phone_keyboard() {
    let mut layout = compute_layout(Viewport::new(440.0, 796.0, 3.0).with_touch(true));
    layout.hide_touch_controls(true);
    let pixels = draw_layout(&layout, &state(InputKind::Keyboard));
    check_golden("hud-440x796-phone-keyboard", &pixels);
    let viewport = Viewport::new(956.0, 400.0, 3.0).with_safe_area(Insets {
        top: 0.0,
        right: 62.0,
        bottom: 21.0,
        left: 62.0,
    });
    let layout = da_ui_model::layout::phone_pad_layout(viewport);
    let pixels = draw_layout(&layout, &state(InputKind::Keyboard));
    check_golden("hud-956x400-phone-keyboard", &pixels);
}

/// The health percent half way through a roll from 88 to 80: the tens stay, the old ones
/// digit goes down and fades, the new one comes down from above (`hud::roller`).
#[test]
fn hud_health_roll_1440x900() {
    let mut state = state(InputKind::Keyboard);
    state.health_level = 1;
    state.health_points = 60;
    state.health_roll = Some(da_ui_model::hud::roller::HealthRoll {
        from: 88,
        progress: 0.5,
    });
    check_golden(
        "hud-health-roll-1440x900",
        &draw_state(Viewport::new(1440.0, 900.0, 1.0), &state),
    );
}

/// The pause blurs the play area and shows a "Paused" badge in its middle, at every size
/// (the user, 2026-12-17).
#[test]
fn hud_paused() {
    for (w, h, dpr, input, name) in [
        (
            1100.0,
            804.0,
            1.0,
            InputKind::Keyboard,
            "hud-paused-1100x804",
        ),
        (
            844.0,
            390.0,
            3.0,
            InputKind::Touch,
            "hud-paused-844x390-touch",
        ),
    ] {
        let mut state = state(input);
        state.paused = true;
        check_golden(name, &draw_state(viewport(w, h, dpr, input), &state));
    }
}

/// Debug mode with the frame statistics: the frame graph in place of the controls legend
/// (or of the walk hint), the game place in place of the item hint (option B of the debug
/// view explorations, the user, 2026-12-17).
#[test]
fn hud_frame_graph() {
    let frame_ms: Vec<f32> = (0..120_u16)
        .map(|frame| match frame {
            31 | 88 => 29.0,
            57 => 24.0,
            104 => 41.0,
            _ => 16.7 + f32::from(frame % 5) * 0.2 - 0.4,
        })
        .collect();
    let graph = hud::frame_graph::FrameGraph {
        frame_ms,
        rates: Some(da_frontend::FrameRates {
            now: 59.8,
            average: 59.5,
            one_percent_low: 43.2,
        }),
        place: Some(da_frontend::GamePlace {
            zone: 120,
            hero_x: 6,
            hero_y: 7,
            tick: 1834,
        }),
    };
    for (w, h, dpr, input, name) in [
        (
            1440.0,
            900.0,
            1.0,
            InputKind::Mouse,
            "hud-frame-graph-1440x900-mouse",
        ),
        (
            844.0,
            390.0,
            3.0,
            InputKind::Touch,
            "hud-frame-graph-844x390-touch",
        ),
        (
            390.0,
            844.0,
            3.0,
            InputKind::Keyboard,
            "hud-frame-graph-390x844-keyboard",
        ),
    ] {
        let mut state = state(input);
        state.frame_graph = Some(graph.clone());
        check_golden(name, &draw_state(viewport(w, h, dpr, input), &state));
    }
}
