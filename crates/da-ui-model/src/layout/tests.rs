//! Ports of `web/ui/layout.test.js` and of the layout tests in `web/ui/shell-helpers.test.js`
//! (commit 43f7f98).

use super::{
    GAME_TILE, INTERACTIVE_PARTS, Insets, Layout, LayoutKind, MAX_VERTICAL_OVERFLOW, OptionsPopup,
    Part, Rect, SMALLEST_LANDSCAPE, TitleLook, VIEW_TILES, Viewport, canvas_geometry,
    compute_layout, fallback_layout, js_round, window_layout,
};

const IPHONE_13_PORTRAIT: Insets = Insets {
    top: 47.0,
    right: 0.0,
    bottom: 34.0,
    left: 0.0,
};
const IPHONE_13_LANDSCAPE: Insets = Insets {
    top: 0.0,
    right: 47.0,
    bottom: 21.0,
    left: 47.0,
};
const NO_INSETS: Insets = Insets {
    top: 0.0,
    right: 0.0,
    bottom: 0.0,
    left: 0.0,
};

fn near(actual: f64, expected: f64, message: &str, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{message}: {actual} is not {expected}"
    );
}

fn layout(width: f64, height: f64, dpr: f64) -> Layout {
    compute_layout(Viewport::new(width, height, dpr))
}

fn touch(width: f64, height: f64, dpr: f64, safe_area: Insets) -> Layout {
    compute_layout(
        Viewport::new(width, height, dpr)
            .with_touch(true)
            .with_safe_area(safe_area),
    )
}

fn rect(r: Option<Rect>) -> Rect {
    r.expect("the layout has this part")
}

struct DeviceRow {
    name: &'static str,
    width: f64,
    height: f64,
    dpr: f64,
    touch: bool,
    safe_area: Insets,
    kind: LayoutKind,
    tile: f64,
    fog: f64,
}

#[expect(
    clippy::too_many_arguments,
    reason = "one row of the device table, as in the JS test"
)]
const fn row(
    name: &'static str,
    width: f64,
    height: f64,
    dpr: f64,
    touch: bool,
    safe_area: Insets,
    kind: LayoutKind,
    tile: f64,
    fog: f64,
) -> DeviceRow {
    DeviceRow {
        name,
        width,
        height,
        dpr,
        touch,
        safe_area,
        kind,
        tile,
        fog,
    }
}

/// The device rows of the layout table: viewport, DPR, input, and the layout and tile it must
/// get. Keyboard, mouse and gamepad rows are `touch: false`.
#[rustfmt::skip]
const DEVICE_ROWS: [DeviceRow; 16] = {
    use LayoutKind::{
        CompactPortrait, PhoneLandscape, Portrait, PortraitScaled, TabletLandscape,
        TabletPortrait, ThreeColumns, TouchLandscape, TwoColumns,
    };
    const SE_TOP: Insets = Insets { top: 20.0, ..NO_INSETS };
    [
        row("laptop 1366 × 768 in a window", 1366.0, 638.0, 1.0, false, NO_INSETS, ThreeColumns, 64.0, 32.0),
        row("laptop 1366 × 768 full screen", 1366.0, 768.0, 1.0, false, NO_INSETS, TwoColumns, 64.0, 62.0),
        row("laptop 1920 × 1080 at 125 % in a window", 1536.0, 734.0, 1.25, false, NO_INSETS, TwoColumns, 51.2, 51.2),
        row("laptop 1920 × 1080 at 125 % full screen", 1536.0, 864.0, 1.25, false, NO_INSETS, TwoColumns, 76.8, 52.4),
        row("Steam Deck full screen", 1280.0, 800.0, 1.0, false, NO_INSETS, TwoColumns, 64.0, 64.0),
        row("desktop 1440 × 900", 1440.0, 900.0, 1.0, false, NO_INSETS, TwoColumns, 64.0, 64.0),
        row("smallest landscape", 692.0, 384.0, 1.0, false, NO_INSETS, ThreeColumns, 32.0, 21.0),
        row("iPhone SE upright", 375.0, 667.0, 2.0, true, SE_TOP, CompactPortrait, 32.0, 30.5),
        row("iPhone SE turned", 667.0, 375.0, 2.0, true, NO_INSETS, PhoneLandscape, 32.0, 32.0),
        row("iPhone 13 upright", 390.0, 844.0, 3.0, true, IPHONE_13_PORTRAIT, Portrait, 32.0, 32.0),
        row("iPhone 13 turned", 844.0, 390.0, 3.0, true, IPHONE_13_LANDSCAPE, PhoneLandscape, 128.0 / 3.0, 3.0),
        row("Galaxy S24 upright", 360.0, 780.0, 3.0, true, NO_INSETS, PortraitScaled, 32.0, 32.0),
        row("Galaxy S24 turned", 780.0, 360.0, 3.0, true, NO_INSETS, PhoneLandscape, 32.0, 36.0),
        row("iPad Air 11 upright", 820.0, 1180.0, 2.0, true, NO_INSETS, TabletPortrait, 64.0, 64.0),
        row("iPad Air 11 turned", 1180.0, 820.0, 2.0, true, NO_INSETS, TabletLandscape, 64.0, 64.0),
        row("touch landscape 1440 × 900", 1440.0, 900.0, 1.0, true, NO_INSETS, TouchLandscape, 64.0, 64.0),
    ]
};

#[test]
fn device_table_gives_the_layout_tile_and_fog_of_each_row() {
    for row in &DEVICE_ROWS {
        let layout = compute_layout(
            Viewport::new(row.width, row.height, row.dpr)
                .with_touch(row.touch)
                .with_safe_area(row.safe_area),
        );
        assert_eq!(layout.kind, row.kind, "{}", row.name);
        near(layout.tile.unwrap().css, row.tile, row.name, 1e-6);
        near(layout.fog.unwrap().width, row.fog, row.name, 1e-6);
        let overflow = layout.overflow.unwrap().total;
        assert!(
            overflow <= MAX_VERTICAL_OVERFLOW + 1e-6,
            "{}: overflow {overflow}",
            row.name
        );
    }
}

#[test]
fn play_area_of_1366_by_638_is_1_px_past_the_top_and_the_bottom() {
    let layout = layout(1366.0, 638.0, 1.0);
    assert_eq!(
        layout.rects.play,
        Some(Rect::new(373.0, -1.0, 640.0, 640.0))
    );
    let overflow = layout.overflow.unwrap();
    assert_eq!(
        (overflow.top, overflow.bottom, overflow.total),
        (1.0, 1.0, 2.0)
    );
}

#[test]
fn two_columns_side_column_and_legend() {
    let rects = layout(1440.0, 900.0, 1.0).rects;
    let side = rects.side_columns[0];
    let play = rect(rects.play);
    let view = rect(rects.view);
    let legend = rect(rects.legend);
    assert_eq!(rects.side_columns.len(), 1);
    assert_eq!(side.w, 340.0);
    assert_eq!(side.h, 704.0 + 12.0 + 56.0);
    assert_eq!(side.x - play.right(), 32.0);
    assert_eq!(legend.w, 640.0);
    assert_eq!(legend.x, view.x - 32.0);
}

#[test]
fn three_columns_have_a_left_column_as_wide_as_the_title_bar_and_300_px_right() {
    let rects = layout(1366.0, 638.0, 1.0).rects;
    let widths: Vec<f64> = rects.side_columns.iter().map(|c| c.w).collect();
    assert_eq!(widths, [TitleLook::bar_width(), 300.0]);
    assert_eq!(TitleLook::bar_width(), 320.0);
    assert_eq!(rect(rects.title).x, rects.side_columns[0].x);
    assert_eq!(rect(rects.health).x, rects.side_columns[1].x);
}

#[test]
fn smallest_landscape_is_692_by_384() {
    assert!(layout(692.0, 384.0, 1.0).is_supported());
    assert!(!layout(691.0, 384.0, 1.0).is_supported());
    assert!(!layout(692.0, 383.0, 1.0).is_supported());
}

#[test]
fn galaxy_s24_upright_is_portrait_scaled_to_0_92() {
    let layout = touch(360.0, 780.0, 3.0, NO_INSETS);
    near(layout.scale, 0.92, "scale", 0.005);
    let play = rect(layout.rects.play);
    near(play.w, 352.0, "play area", 1e-6);
    near(play.x, 4.0, "play area left", 1e-6);
}

#[test]
fn touch_sizes_of_walk_pad_and_attack_for_each_layout() {
    let sizes = |width, height, dpr, safe_area| {
        let rects = touch(width, height, dpr, safe_area).rects;
        (rect(rects.walk_pad).w, rect(rects.attack).w)
    };
    assert_eq!(sizes(1440.0, 900.0, 1.0, NO_INSETS), (172.0, 172.0));
    assert_eq!(sizes(1180.0, 820.0, 2.0, NO_INSETS), (172.0, 146.0));
    assert_eq!(sizes(820.0, 1180.0, 2.0, NO_INSETS), (172.0, 172.0));
    assert_eq!(sizes(390.0, 844.0, 3.0, IPHONE_13_PORTRAIT), (160.0, 160.0));
    assert_eq!(sizes(375.0, 667.0, 2.0, NO_INSETS), (132.0, 132.0));
    assert_eq!(sizes(667.0, 375.0, 2.0, NO_INSETS), (124.0, 93.5));
}

#[test]
fn phone_portrait_has_a_health_block_between_title_and_inventory() {
    for safe_area in [NO_INSETS, IPHONE_13_PORTRAIT] {
        let rects = touch(390.0, 844.0, 3.0, safe_area).rects;
        let health = rect(rects.health);
        let title = rect(rects.title);
        let inventory = rect(rects.inventory);
        assert_eq!(health.w, inventory.w);
        assert!(health.y >= title.bottom());
        assert!(inventory.y >= health.bottom());
    }
}

#[test]
fn phone_portrait_prompt_line_is_above_the_walk_hint_and_both_are_as_high_as_the_buttons() {
    for safe_area in [NO_INSETS, IPHONE_13_PORTRAIT] {
        let rects = touch(390.0, 844.0, 3.0, safe_area).rects;
        let item_prompt = rect(rects.item_prompt);
        let walk_hint = rect(rects.walk_hint);
        let map = rect(rects.map_button);
        let journal = rect(rects.journal_button);
        assert_eq!(item_prompt.y, map.y);
        assert_eq!(item_prompt.bottom(), walk_hint.y);
        assert_eq!(walk_hint.bottom(), map.bottom());
        assert_eq!(journal.y, map.y);
        assert_eq!(item_prompt.x, walk_hint.x);
        assert!(item_prompt.right() <= map.x);
    }
}

#[test]
fn ipad_air_11_turned_has_206_px_side_columns() {
    let rects = touch(1180.0, 820.0, 2.0, NO_INSETS).rects;
    let widths: Vec<f64> = rects.side_columns.iter().map(|c| c.w).collect();
    assert_eq!(widths, [206.0, 206.0]);
}

#[test]
fn phone_landscape_has_3_item_columns_from_a_170_px_column() {
    assert_eq!(
        touch(667.0, 375.0, 2.0, NO_INSETS).inventory_columns,
        Some(2)
    );
    assert_eq!(
        touch(780.0, 360.0, 3.0, NO_INSETS).inventory_columns,
        Some(3)
    );
    assert_eq!(
        touch(844.0, 390.0, 3.0, IPHONE_13_LANDSCAPE).inventory_columns,
        Some(3)
    );
}

#[test]
fn title_takes_two_lines_when_the_name_does_not_fit_on_one_line() {
    let narrow = touch(667.0, 375.0, 2.0, NO_INSETS).rects;
    assert_eq!(narrow.side_columns[0].w, 141.5);
    assert_eq!(rect(narrow.title).h, 90.0);
    assert_eq!(TitleLook::Medium.height(250.0), 72.0);
    assert_eq!(TitleLook::Big.height(340.0), 104.0);
    assert_eq!(TitleLook::Big.height(200.0), 128.0);
    assert_eq!(TitleLook::Bar.height(374.0), 56.0);
    assert_eq!(TitleLook::Bar.height(500.0), 56.0);
    assert_eq!(TitleLook::for_column(319.0), TitleLook::Big);
    assert_eq!(TitleLook::for_column(320.0), TitleLook::PaddedBar);
    assert_eq!(TitleLook::PaddedBar.height(320.0), 68.0);
    let three = layout(1366.0, 638.0, 1.0).rects;
    assert_eq!(rect(three.title).h, 68.0);
}

#[test]
fn browser_zoom_with_dpr_1_1_gives_a_whole_multiple_of_32_device_px() {
    for (width, height) in [(1366.0, 638.0), (1241.0, 580.0), (1745.0, 818.0)] {
        let layout = layout(width, height, 1.1);
        assert!(layout.is_supported());
        let tile = layout.tile.unwrap();
        assert_eq!(tile.device % 32, 0);
        near(
            tile.css * 1.1,
            f64::from(tile.device),
            "tile in device px",
            1e-6,
        );
        let view_x = rect(layout.rects.view).x * 1.1;
        near(view_x, js_round(view_x), "view starts on a device px", 1e-6);
    }
}

#[test]
fn layout_chooses_the_tile_again_when_the_dpr_changes() {
    assert_eq!(layout(1536.0, 864.0, 1.25).tile.unwrap().device, 96);
    assert_eq!(layout(1536.0, 864.0, 1.0).tile.unwrap().device, 64);
}

#[test]
fn fog_fade_is_the_outer_0_55_tile_and_a_narrow_ring_cuts_the_solid_part_first() {
    let full = layout(1440.0, 900.0, 1.0).fog.unwrap();
    near(full.fade, 0.55 * 64.0, "fade", 1e-6);
    near(full.solid, 64.0 - 0.55 * 64.0, "solid", 1e-6);
    let half = layout(1366.0, 638.0, 1.0).fog.unwrap();
    near(half.fade, 32.0, "fade", 1e-6);
    near(half.solid, 0.0, "solid", 1e-6);
}

#[test]
fn keyboard_portrait_below_390_by_844_is_not_supported_and_touch_gets_a_portrait_layout() {
    assert_eq!(layout(375.0, 667.0, 2.0).kind, LayoutKind::NotSupported);
    assert_eq!(layout(390.0, 844.0, 3.0).kind, LayoutKind::Portrait);
}

#[test]
fn options_popup_is_a_sheet_on_small_screens_and_centered_on_big_screens() {
    assert_eq!(
        touch(390.0, 844.0, 3.0, NO_INSETS).options_popup,
        OptionsPopup::Sheet
    );
    assert_eq!(
        layout(1440.0, 900.0, 1.0).options_popup,
        OptionsPopup::Centered
    );
}

#[test]
fn options_popup_shows_whenever_it_fits() {
    let popup = |width, height| layout(width, height, 1.0).options_popup;
    assert_eq!(popup(1024.0, 599.0), OptionsPopup::Centered);
    assert_eq!(popup(800.0, 500.0), OptionsPopup::Centered);
    assert_eq!(popup(1024.0, 479.0), OptionsPopup::Sheet);
    assert_eq!(popup(692.0, 384.0), OptionsPopup::Sheet);
    assert_eq!(popup(559.0, 900.0), OptionsPopup::Sheet);
}

/// All parts except the play area: the corner buttons of the desktop layouts are on its fog.
const BLOCK_PARTS: [Part; 10] = [
    Part::Title,
    Part::Health,
    Part::Inventory,
    Part::ItemPrompt,
    Part::Legend,
    Part::WalkHint,
    Part::WalkPad,
    Part::Attack,
    Part::MapButton,
    Part::JournalButton,
];

fn check_rules(layout: &Layout, where_: &str) {
    let viewport = layout.viewport;
    let tile = layout.tile.unwrap();
    let fog = layout.fog.unwrap();
    let rects = &layout.rects;
    assert_eq!(tile.device % 32, 0, "{where_}");
    // A phone in landscape can have a play area as high as the screen: the fog fills the
    // rest.
    let full_height = layout.kind == LayoutKind::PhoneLandscape
        && (rect(rects.play).h - viewport.height).abs() < 1.0 / viewport.dpr + 1e-6;
    assert!(
        full_height || fog.width >= tile.css / 2.0 - 1e-6 && fog.width <= tile.css + 1e-6,
        "fog {where_}"
    );
    assert!(
        fog.width >= super::phone_landscape::MIN_FOG - 1e-6,
        "fog {where_}"
    );
    assert!(
        layout.overflow.unwrap().total <= MAX_VERTICAL_OVERFLOW + 1e-6,
        "overflow {where_}"
    );
    // Snapping the view to a device px can move the outer edge of the fog by less than 1
    // device px.
    let device_px = 1.0 / viewport.dpr + 1e-6;
    let play = rect(rects.play);
    assert!(
        play.x >= -device_px && play.right() <= viewport.width + device_px,
        "horizontal {where_}"
    );
    let safe_box = viewport.safe_box();
    let view = rect(rects.view);
    for part in INTERACTIVE_PARTS {
        let Some(r) = rects.get(part) else { continue };
        assert!(r.w > 0.0 && r.h > 0.0, "{part:?} is empty: {where_}");
        // A view as high as the screen can go into the bottom inset.
        let limit = if full_height && part == Part::View {
            Rect::new(
                safe_box.x,
                safe_box.y,
                safe_box.w,
                viewport.height - safe_box.y,
            )
        } else {
            safe_box
        };
        assert!(
            r.is_inside(limit),
            "{part:?} outside the safe area: {where_} {r:?}"
        );
        if part != Part::View {
            assert!(!r.overlaps(view), "{part:?} covers the view: {where_}");
        }
    }
    let present: Vec<(Part, Rect)> = BLOCK_PARTS
        .iter()
        .filter_map(|&part| rects.get(part).map(|r| (part, r)))
        .collect();
    for (i, (a, ra)) in present.iter().enumerate() {
        for (b, rb) in &present[i + 1..] {
            assert!(!ra.overlaps(*rb), "{a:?} and {b:?} overlap: {where_}");
        }
    }
}

#[test]
fn every_supported_layout_keeps_its_rules_on_many_viewports() {
    let mut checked = 0;
    for width in (320..=3840).step_by(97) {
        for height in (320..=2160).step_by(89) {
            for dpr in [1.0, 1.1, 1.25, 1.5, 2.0, 3.0] {
                for is_touch in [false, true] {
                    for safe_area in [NO_INSETS, IPHONE_13_PORTRAIT, IPHONE_13_LANDSCAPE] {
                        let viewport = Viewport::new(f64::from(width), f64::from(height), dpr)
                            .with_touch(is_touch)
                            .with_safe_area(safe_area);
                        let layout = compute_layout(viewport);
                        if !layout.is_supported() {
                            continue;
                        }
                        checked += 1;
                        let where_ = format!(
                            "{width} × {height} DPR {dpr} touch {is_touch} {safe_area:?} {:?}",
                            layout.kind
                        );
                        check_rules(&layout, &where_);
                    }
                }
            }
        }
    }
    assert!(checked > 1000, "only {checked} layouts checked");
}

// Ports of the layout tests of `shell-helpers.test.js`.

fn is_whole(value: f64) -> bool {
    (value - js_round(value)).abs() < 1e-6
}

#[test]
fn canvas_has_whole_device_pixels_and_the_view_on_a_pixel() {
    let rows = [
        (1440.0, 900.0, 1.0, false, NO_INSETS),
        (1536.0, 734.0, 1.25, false, NO_INSETS),
        (1536.0, 864.0, 1.25, false, NO_INSETS),
        (1366.0, 638.0, 1.0, false, NO_INSETS),
        (
            390.0,
            844.0,
            3.0,
            true,
            Insets {
                top: 47.0,
                bottom: 34.0,
                ..NO_INSETS
            },
        ),
        (360.0, 780.0, 3.0, true, NO_INSETS),
        (1000.0, 700.0, 1.1, false, NO_INSETS),
    ];
    for (width, height, dpr, is_touch, safe_area) in rows {
        let where_ = format!("{width} × {height} at DPR {dpr}");
        let layout = compute_layout(
            Viewport::new(width, height, dpr)
                .with_touch(is_touch)
                .with_safe_area(safe_area),
        );
        assert!(layout.is_supported(), "{where_}");
        let play = rect(layout.rects.play);
        let view = rect(layout.rects.view);
        let canvas = canvas_geometry(play, view, dpr);
        assert!(
            is_whole(canvas.css.x * dpr) && is_whole(canvas.css.y * dpr),
            "canvas starts on a device pixel: {where_}"
        );
        assert!(
            (canvas.css.w * dpr - f64::from(canvas.device.width)).abs() < 1e-6,
            "CSS size = device size / DPR: {where_}"
        );
        assert!(
            canvas.css.x <= play.x + 1e-6 && canvas.css.right() >= play.right() - 1e-6,
            "covers the play area: {where_}"
        );
        let view_device = VIEW_TILES * GAME_TILE * layout.tile.unwrap().device_px_per_game_px;
        let view_right = i64::from(canvas.view_in_canvas.0) + i64::from(view_device);
        assert!(
            view_right <= i64::from(canvas.device.width),
            "the view is in the canvas: {where_}"
        );
    }
}

#[test]
fn smallest_landscape_has_a_layout_and_one_pixel_less_has_none() {
    let (width, height) = (SMALLEST_LANDSCAPE.w, SMALLEST_LANDSCAPE.h);
    assert!(layout(width, height, 1.0).is_supported());
    assert!(!layout(width - 1.0, height, 1.0).is_supported());
    assert!(!layout(width, height - 5.0, 1.0).is_supported());
}

#[test]
fn too_small_window_gets_a_smaller_layout_when_the_player_continues() {
    let small = Viewport::new(600.0, 340.0, 2.0);
    assert!(!compute_layout(small).is_supported());
    let result = fallback_layout(small).expect("a smaller layout");
    assert!(result.scale < 1.0);
    assert!(result.layout.is_supported());
    assert!(result.layout.viewport.width * result.scale <= small.width + 1e-6);
    assert!(result.layout.viewport.height * result.scale <= small.height + 1e-6);
    let tile = result.layout.tile.unwrap().css;
    assert!(
        tile * result.scale < tile,
        "the tiles are smaller than in the virtual layout"
    );
}

// Tests of the Rust API that the JS did not have.

#[test]
fn window_layout_shows_the_message_until_the_player_continues() {
    let small = Viewport::new(600.0, 340.0, 2.0);
    let first = window_layout(small, false);
    assert!(first.too_small);
    assert_eq!(first.scale, 1.0);
    assert!(!first.layout.is_supported());
    let smaller = window_layout(small, true);
    assert!(!smaller.too_small);
    assert!(smaller.scale < 1.0);
    assert!(smaller.layout.is_supported());
    let big = window_layout(Viewport::new(1440.0, 900.0, 1.0), false);
    assert!(!big.too_small);
    assert_eq!(big.scale, 1.0);
}

#[test]
fn a_viewport_in_device_pixels_gives_the_same_layout_as_in_points() {
    let from_device = Viewport::from_device_pixels(
        1170,
        2532,
        3.0,
        Insets {
            top: 141.0,
            right: 0.0,
            bottom: 102.0,
            left: 0.0,
        },
        true,
        false,
    );
    assert_eq!(
        compute_layout(from_device),
        touch(390.0, 844.0, 3.0, IPHONE_13_PORTRAIT)
    );
}

#[test]
fn empty_or_broken_viewports_are_not_supported() {
    for (width, height, dpr) in [
        (0.0, 900.0, 1.0),
        (1440.0, 0.0, 1.0),
        (1440.0, 900.0, 0.0),
        (f64::NAN, 900.0, 1.0),
        (f64::INFINITY, 900.0, 1.0),
    ] {
        assert_eq!(layout(width, height, dpr).kind, LayoutKind::NotSupported);
    }
}

#[test]
fn js_round_takes_halves_up() {
    assert_eq!(js_round(2.5), 3.0);
    assert_eq!(js_round(-2.5), -2.0);
    assert_eq!(js_round(-2.6), -3.0);
    assert_eq!(js_round(0.4), 0.0);
}

/// Touch layouts with Attack in a side column have Map over Journal, directly on the left of
/// Attack.
#[test]
fn map_is_over_journal_on_the_left_of_attack() {
    for (width, height) in [
        (1440.0, 900.0),
        (1366.0, 638.0),
        (1180.0, 820.0),
        (844.0, 390.0),
    ] {
        let rects = touch(width, height, 2.0, NO_INSETS).rects;
        let (attack, map, journal) = (
            rect(rects.attack),
            rect(rects.map_button),
            rect(rects.journal_button),
        );
        assert_eq!(map.x, journal.x, "{width} × {height}");
        assert!(map.bottom() < journal.y, "{width} × {height}");
        assert!(map.right() < attack.x, "{width} × {height}");
        assert!(attack.x - map.right() <= 16.0, "{width} × {height}");
    }
}

/// Three columns (1366 × 638) have Map and Journal side by side under the title, at full size.
#[test]
fn three_columns_have_map_and_journal_under_the_title() {
    let rects = layout(1366.0, 638.0, 1.0).rects;
    let (title, map, journal) = (
        rect(rects.title),
        rect(rects.map_button),
        rect(rects.journal_button),
    );
    let left = rects.side_columns[0];
    assert_eq!((map.w, journal.w), (64.0, 64.0));
    assert_eq!(map.y, title.bottom() + 16.0);
    assert_eq!(journal.y, map.y);
    assert!(map.right() < journal.x);
    assert!(map.x >= left.x && journal.right() <= left.right());
    assert!(rect(rects.legend).y > map.bottom());
}

/// In the touch layouts with side columns, the walk pad and Attack are twice as far from the
/// game area as from the sides of the screen (five times on a phone), at the same height. A
/// pad bigger than Attack has the bottom of Attack.
#[test]
fn walk_pad_and_attack_are_nearer_to_the_sides_than_to_the_game() {
    for (width, height) in [
        (1440.0, 900.0),
        (1366.0, 638.0),
        (1180.0, 820.0),
        (844.0, 390.0),
    ] {
        let layout = touch(width, height, 2.0, NO_INSETS);
        let area = Rect::new(0.0, 0.0, width, height);
        let (pad, attack) = (rect(layout.rects.walk_pad), rect(layout.rects.attack));
        let play = rect(layout.rects.play);
        let pad_center = pad.x + pad.w / 2.0;
        let times = if layout.kind == LayoutKind::PhoneLandscape {
            5.0
        } else {
            2.0
        };
        near(
            play.x - pad.right(),
            times * (pad.x - area.x),
            "pad gaps",
            1e-6,
        );
        let map = rect(layout.rects.map_button);
        assert!(map.x >= play.right() - 1e-6, "map off the game area");
        // When Map and Journal need the room, Attack is nearer to the side.
        if map.x > play.right() + 1e-3 {
            near(
                attack.x - play.right(),
                times * (area.right() - attack.right()),
                "attack gaps",
                1e-6,
            );
        }
        if pad.h > attack.h {
            near(pad.bottom(), attack.bottom(), "bottom", 1e-6);
        } else {
            near(
                pad.y + pad.h / 2.0,
                attack.y + attack.h / 2.0,
                "height",
                1e-6,
            );
        }
        let hint = rect(layout.rects.walk_hint);
        assert!(hint.x >= area.x, "hint inside");
        if hint.x > area.x {
            near(hint.x + hint.w / 2.0, pad_center, "hint over the pad", 1e-6);
        }
    }
}
