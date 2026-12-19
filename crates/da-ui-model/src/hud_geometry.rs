//! Pure helpers of the HUD parts (health, inventory, corner buttons, speech bubble): the
//! health meter, the item layout for each layout kind, the scroll that keeps an item in view,
//! the map from screen points to play-area pixels, and the place of the speech bubble.
//!
//! A port of the deleted `web/ui/hud-geometry.js` (read it with
//! `git show 43f7f98:web/ui/hud-geometry.js`).

use std::ops::Range;

use crate::Rgba;
use crate::layout::{GAME_TILE, Layout, LayoutKind, Rect, VIEW_TILES, js_round};

/// The width and height of the play area of the game, in game pixels.
pub const PLAY_AREA_PIXELS: u32 = GAME_TILE * VIEW_TILES;

/// The two colors of the health meter for one level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeterColors {
    /// The color of the damage arc.
    pub damage: Rgba,
    /// The color of the part that is not damaged.
    pub rest: Rgba,
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba { r, g, b, a: 255 }
}

/// The meter colors of the original (`METER_COLORS` and `STATIC_COLORS` in
/// `crates/da-render/src/window.rs`) for each level.
pub const METER_COLORS: [MeterColors; 3] = [
    MeterColors {
        damage: rgb(0xFF, 0xFF, 0x00),
        rest: rgb(0x00, 0xFF, 0x00),
    },
    MeterColors {
        damage: rgb(0xFF, 0x00, 0x00),
        rest: rgb(0xFF, 0xFF, 0x00),
    },
    MeterColors {
        damage: rgb(0x00, 0x00, 0x00),
        rest: rgb(0xFF, 0x00, 0x00),
    },
];

const POINTS_PER_LEVEL: i16 = 100;
/// The text ids of the health words.
const HEALTH_WORDS: [&str; 3] = ["hud-healthy", "hud-hurt", "hud-badly-hurt"];

/// The health meter for one health level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthState {
    pub colors: MeterColors,
    /// The part of the circle that the damage arc covers, 0 to 1.
    pub damage_fraction: f64,
    /// The health that is left, of the 3 levels together, 0 to 100.
    pub percent: u8,
    pub word: &'static str,
}

/// The health meter for the `health_level` (1 to 3) and `health_points` (damage in the
/// level, 0 to 100) of the core. The damage arc starts at the top and grows clockwise, as in
/// the original. Values out of range stay on the nearest level and in 0 to 100 points.
#[must_use]
pub fn health_state(level: i16, points: i16) -> HealthState {
    let level_index = level.saturating_sub(1).clamp(0, 2);
    let index = usize::try_from(level_index).unwrap_or(0);
    let in_level = points.clamp(0, POINTS_PER_LEVEL);
    let per_level = f64::from(POINTS_PER_LEVEL);
    let damage = f64::from(level_index) * per_level + f64::from(in_level);
    let total = 3.0 * per_level;
    let percent = js_round(100.0 - (100.0 * damage) / total).clamp(0.0, 100.0);
    HealthState {
        colors: METER_COLORS[index],
        damage_fraction: f64::from(in_level) / per_level,
        percent: percent_to_u8(percent),
        word: da_i18n::text(HEALTH_WORDS[index]),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is a whole number from 0 to 100"
)]
fn percent_to_u8(percent: f64) -> u8 {
    percent as u8
}

/// How the inventory shows the items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryMode {
    /// Rows with the item names; else icon tiles with the name in a tooltip.
    pub named: bool,
    /// The number of columns of the grid; 0 for a row.
    pub columns: u32,
    /// One row that scrolls to the side (phone portrait); else a grid that scrolls down.
    pub row: bool,
}

/// How the inventory shows the items for a layout kind. `inventory_columns` is the value of
/// the layout ([`Layout::inventory_columns`]): the icon columns of phone landscape (`None`:
/// two), and the name columns of the tablet portrait (`None`: three) and of the phone
/// portrait for keys (`None`: one row of icons).
#[must_use]
pub fn inventory_mode(kind: LayoutKind, inventory_columns: Option<u32>) -> InventoryMode {
    use LayoutKind::{
        CompactPortrait, Portrait, PortraitScaled, TabletLandscape, TabletPortrait, ThreeColumns,
        TouchLandscape, TwoColumns,
    };
    let named = |columns| InventoryMode {
        named: true,
        columns,
        row: false,
    };
    let icons = |columns| InventoryMode {
        named: false,
        columns,
        row: false,
    };
    let row = InventoryMode {
        named: false,
        columns: 0,
        row: true,
    };
    match kind {
        TwoColumns | TouchLandscape | TabletLandscape | ThreeColumns => named(1),
        LayoutKind::TvRails => icons(crate::layout::tv_rails::INVENTORY_COLUMNS),
        TabletPortrait => named(inventory_columns.unwrap_or(3)),
        Portrait | PortraitScaled => inventory_columns.map_or(row, named),
        CompactPortrait => row,
        LayoutKind::PhoneLandscape | LayoutKind::NotSupported => {
            icons(inventory_columns.unwrap_or(2))
        }
    }
}

impl Layout {
    /// How the inventory shows the items in this layout.
    #[must_use]
    pub fn inventory_mode(&self) -> InventoryMode {
        inventory_mode(self.kind, self.inventory_columns)
    }
}

/// The size of the square icon tiles that fill `width` with `columns` and equal gaps.
#[must_use]
pub fn tile_side(width: f64, columns: f64, gap: f64) -> f64 {
    0.0_f64.max(((width - (columns - 1.0) * gap) / columns).floor())
}

/// The scroll position that shows the item span [`start`, `start` + `size`) in a view of
/// `view_size` that is at `scroll` now. It changes the scroll as little as possible.
#[must_use]
pub fn scroll_to_show(start: f64, size: f64, view_size: f64, scroll: f64) -> f64 {
    if start < scroll {
        return start;
    }
    if start + size > scroll + view_size {
        return 0.0_f64.max(start + size - view_size);
    }
    scroll
}

/// A point in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// One pixel of the play area of the game, 0 to 287 on each axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GamePixel {
    pub x: u32,
    pub y: u32,
}

/// The play-area pixel under a screen point, or `None` outside the clear view. `shown` is
/// the rectangle where the host shows the play region; `play` and `view` are the rectangles
/// of the layout. The ratio of `shown` to `play` includes the scale of the fallback layout.
#[must_use]
pub fn client_to_game(point: Point, shown: Rect, play: Rect, view: Rect) -> Option<GamePixel> {
    let pixels = f64::from(PLAY_AREA_PIXELS);
    let ratio = play.w / shown.w;
    let x = ((point.x - shown.x) * ratio - (view.x - play.x)) * (pixels / view.w);
    let y = ((point.y - shown.y) * ratio - (view.y - play.y)) * (pixels / view.h);
    let inside = (0.0..pixels).contains(&x) && (0.0..pixels).contains(&y);
    inside.then(|| GamePixel {
        x: floor_to_u32(x),
        y: floor_to_u32(y),
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is in 0 to 288"
)]
fn floor_to_u32(v: f64) -> u32 {
    v.floor() as u32
}

/// The screen point of a play-area pixel.
#[must_use]
pub fn game_to_stage(x: f64, y: f64, view: Rect) -> Point {
    let pixels = f64::from(PLAY_AREA_PIXELS);
    Point {
        x: view.x + (x * view.w) / pixels,
        y: view.y + (y * view.h) / pixels,
    }
}

/// What [`place_bubble`] needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BubbleRequest {
    /// The point of the chevron tip.
    pub anchor: Point,
    /// The width and height of the bubble.
    pub size: (f64, f64),
    pub bounds: Rect,
    /// The height of the chevron.
    pub chevron: f64,
    /// The least distance from the chevron tip to the bubble sides.
    pub tip_inset: f64,
    /// The usual distance from the left side of the bubble to the chevron tip.
    pub tip_from_left: f64,
}

/// The place of the speech bubble.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BubblePlace {
    pub left: f64,
    pub top: f64,
    /// The bubble is under the anchor.
    pub below: bool,
    /// The x of the chevron tip in the bubble.
    pub tip_x: f64,
}

/// The place of the speech bubble. The bubble goes above the anchor when it fits in
/// `bounds`, else under it. It stays inside `bounds` on the x axis; the chevron tip stays on
/// the anchor, at least `tip_inset` from the bubble sides.
#[must_use]
pub fn place_bubble(request: BubbleRequest) -> BubblePlace {
    let BubbleRequest {
        anchor,
        size: (width, height),
        bounds,
        chevron,
        tip_inset,
        tip_from_left,
    } = request;
    let above = anchor.y - chevron - height;
    let below = above < bounds.y;
    let top = if below { anchor.y + chevron } else { above };
    let max_left = bounds.x + bounds.w - width;
    let left = bounds.x.max((anchor.x - tip_from_left).min(max_left));
    let tip_x = tip_inset.max((anchor.x - left).min(width - tip_inset));
    BubblePlace {
        left,
        top,
        below,
        tip_x,
    }
}

/// A part of a text, for the highlight of capital words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapsPart {
    pub text: String,
    /// A run of words in capitals (see [`caps_runs`]).
    pub caps: bool,
}

/// The byte ranges of the runs of words in capitals of `text`, for the highlight of the
/// journal and the bubbles (names, places, things). A word is a run of letters with no
/// letter before or after it. Words in capitals with only spaces between them are one run
/// ("CRÁNEO DE CRISTAL", "SI A LA"). A run of one letter only ("A veces") is not a run.
#[must_use]
pub fn caps_runs(text: &str) -> Vec<Range<usize>> {
    // The words of capitals: their byte ranges and their letter counts.
    let mut words: Vec<(Range<usize>, usize)> = Vec::new();
    let mut word: Option<(usize, usize, bool)> = None;
    let mut end = |word: Option<(usize, usize, bool)>, byte: usize| {
        if let Some((start, letters, true)) = word {
            words.push((start..byte, letters));
        }
    };
    for (byte, letter) in text.char_indices() {
        if is_letter(letter) {
            let current = word.get_or_insert((byte, 0, true));
            current.1 += 1;
            current.2 &= is_capital(letter);
        } else {
            end(word.take(), byte);
        }
    }
    end(word, text.len());
    // Only spaces, at least one.
    let spaces =
        |range: Range<usize>| !range.is_empty() && text[range].chars().all(|letter| letter == ' ');
    let mut runs: Vec<(Range<usize>, usize)> = Vec::new();
    for (range, letters) in words {
        match runs.last_mut() {
            Some((run, run_letters)) if spaces(run.end..range.start) => {
                run.end = range.end;
                *run_letters += letters;
            }
            _ => runs.push((range, letters)),
        }
    }
    runs.into_iter()
        .filter(|(_, letters)| *letters > 1)
        .map(|(run, _)| run)
        .collect()
}

/// The text split into parts, where the runs of [`caps_runs`] are marked (`caps`).
#[must_use]
pub fn split_caps(text: &str) -> Vec<CapsPart> {
    let mut parts = Vec::new();
    let mut last = 0;
    for run in caps_runs(text) {
        if run.start > last {
            parts.push(CapsPart {
                text: text[last..run.start].to_owned(),
                caps: false,
            });
        }
        parts.push(CapsPart {
            text: text[run.clone()].to_owned(),
            caps: true,
        });
        last = run.end;
    }
    if last < text.len() {
        parts.push(CapsPart {
            text: text[last..].to_owned(),
            caps: false,
        });
    }
    parts
}

/// `\p{L}` of the JS pattern. Rust has no test for the Letter category; `is_alphabetic` also
/// accepts some marks and letter numbers.
fn is_letter(c: char) -> bool {
    c.is_alphabetic()
}

/// `\p{Lu}` of the JS pattern.
fn is_capital(c: char) -> bool {
    c.is_uppercase() && c.is_alphabetic()
}

/// The scroll position of a text box that matches the line `scroll` of `last_scroll` of the
/// bubble of the core: the core scrolls by lines of the original bubble.
#[must_use]
pub fn scroll_from_lines(scroll: f64, last_scroll: f64, max_scroll: f64) -> f64 {
    if last_scroll <= 0.0 || max_scroll <= 0.0 {
        return 0.0;
    }
    js_round((scroll.min(last_scroll) / last_scroll) * max_scroll)
}

#[cfg(test)]
mod tests {
    use super::{
        BubblePlace, BubbleRequest, CapsPart, GamePixel, InventoryMode, PLAY_AREA_PIXELS, Point,
        caps_runs, client_to_game, game_to_stage, health_state, inventory_mode, place_bubble,
        scroll_from_lines, scroll_to_show, split_caps, tile_side,
    };
    use crate::Rgba;
    use crate::layout::{LayoutKind, Rect, Viewport, compute_layout};

    const GREEN: Rgba = Rgba {
        r: 0x00,
        g: 0xFF,
        b: 0x00,
        a: 255,
    };
    const YELLOW: Rgba = Rgba {
        r: 0xFF,
        g: 0xFF,
        b: 0x00,
        a: 255,
    };
    const RED: Rgba = Rgba {
        r: 0xFF,
        g: 0x00,
        b: 0x00,
        a: 255,
    };
    const BLACK: Rgba = Rgba {
        r: 0x00,
        g: 0x00,
        b: 0x00,
        a: 255,
    };

    #[test]
    fn full_health_is_100_percent_with_green_rest_and_yellow_damage() {
        let state = health_state(1, 1);
        assert_eq!(state.percent, 100);
        assert_eq!(state.colors.rest, GREEN);
        assert_eq!(state.colors.damage, YELLOW);
        assert!((state.damage_fraction - 0.01).abs() < f64::EPSILON);
        assert_eq!(state.word, "Healthy");
    }

    #[test]
    fn each_level_moves_the_meter_colors_one_step() {
        assert_eq!(health_state(2, 50).colors.rest, YELLOW);
        assert_eq!(health_state(3, 50).colors.rest, RED);
        assert_eq!(health_state(3, 50).colors.damage, BLACK);
        assert_eq!(health_state(2, 50).percent, 50);
        assert_eq!(health_state(3, 100).percent, 0);
        assert_eq!(health_state(3, 100).word, "Badly hurt");
    }

    #[test]
    fn health_levels_out_of_range_stay_on_the_nearest_level() {
        assert_eq!(health_state(0, 10).colors.rest, GREEN);
        assert_eq!(health_state(9, 10).colors.rest, RED);
        assert_eq!(health_state(1, 0).percent, 100);
        assert_eq!(health_state(i16::MIN, -5).percent, 100);
        assert_eq!(health_state(i16::MAX, 500).percent, 0);
    }

    #[test]
    fn inventory_mode_by_layout_kind() {
        assert_eq!(
            inventory_mode(LayoutKind::TwoColumns, None),
            InventoryMode {
                named: true,
                columns: 1,
                row: false
            }
        );
        assert_eq!(
            inventory_mode(LayoutKind::TabletPortrait, None),
            InventoryMode {
                named: true,
                columns: 3,
                row: false
            }
        );
        assert_eq!(
            inventory_mode(LayoutKind::PhoneLandscape, Some(3)),
            InventoryMode {
                named: false,
                columns: 3,
                row: false
            }
        );
        assert_eq!(
            inventory_mode(LayoutKind::Portrait, Some(2)),
            InventoryMode {
                named: true,
                columns: 2,
                row: false
            }
        );
        assert!(inventory_mode(LayoutKind::ThreeColumns, None).named);
        assert!(inventory_mode(LayoutKind::Portrait, None).row);
        assert!(inventory_mode(LayoutKind::CompactPortrait, None).row);
    }

    #[test]
    fn phone_landscape_layouts_give_the_inventory_mode_their_columns() {
        let layout = compute_layout(Viewport::new(844.0, 390.0, 3.0).with_touch(true));
        assert_eq!(layout.kind, LayoutKind::PhoneLandscape);
        assert_eq!(
            Some(layout.inventory_mode().columns),
            layout.inventory_columns
        );
    }

    #[test]
    fn icon_tiles_fill_the_width_with_equal_gaps() {
        assert!((tile_side(160.0, 3.0, 8.0) - 48.0).abs() < f64::EPSILON);
        assert!((tile_side(100.0, 2.0, 8.0) - 46.0).abs() < f64::EPSILON);
    }

    #[test]
    fn scroll_to_show_moves_the_least_to_show_an_item() {
        let cases = [
            ((0.0, 52.0, 200.0, 0.0), 0.0),
            ((240.0, 52.0, 200.0, 0.0), 92.0),
            ((60.0, 52.0, 200.0, 120.0), 60.0),
            ((130.0, 52.0, 200.0, 100.0), 100.0),
        ];
        for ((start, size, view, scroll), expected) in cases {
            let got = scroll_to_show(start, size, view, scroll);
            assert!(
                (got - expected).abs() < f64::EPSILON,
                "{got} is not {expected}"
            );
        }
    }

    const fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn client_to_game_maps_the_clear_view_to_play_area_pixels() {
        let play = Rect::new(100.0, 50.0, 352.0, 352.0);
        let view = Rect::new(132.0, 82.0, 288.0, 288.0);
        let shown = play;
        assert_eq!(
            client_to_game(point(132.0, 82.0), shown, play, view),
            Some(GamePixel { x: 0, y: 0 })
        );
        assert_eq!(
            client_to_game(point(419.9, 369.9), shown, play, view),
            Some(GamePixel { x: 287, y: 287 })
        );
        assert_eq!(client_to_game(point(120.0, 200.0), shown, play, view), None);
        assert_eq!(client_to_game(point(420.0, 200.0), shown, play, view), None);
    }

    #[test]
    fn client_to_game_works_at_tile_64_and_with_a_scaled_stage() {
        let play = Rect::new(0.0, 0.0, 640.0, 640.0);
        let view = Rect::new(32.0, 32.0, 576.0, 576.0);
        let scaled = Rect::new(10.0, 10.0, 320.0, 320.0);
        assert_eq!(
            client_to_game(
                point(10.0 + 16.0 + 144.0, 10.0 + 16.0 + 144.0),
                scaled,
                play,
                view
            ),
            Some(GamePixel { x: 144, y: 144 })
        );
    }

    #[test]
    fn game_to_stage_is_the_inverse_of_client_to_game() {
        let view = Rect::new(132.0, 82.0, 576.0, 576.0);
        let stage = game_to_stage(100.0, 200.0, view);
        assert_eq!(stage, point(332.0, 482.0));
        let play = Rect::new(100.0, 50.0, 640.0, 640.0);
        assert_eq!(
            client_to_game(stage, play, play, view),
            Some(GamePixel { x: 100, y: 200 })
        );
        assert_eq!(PLAY_AREA_PIXELS, 288);
    }

    fn bubble(anchor: Point) -> BubblePlace {
        place_bubble(BubbleRequest {
            anchor,
            size: (200.0, 100.0),
            bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
            chevron: 20.0,
            tip_inset: 16.0,
            tip_from_left: 50.0,
        })
    }

    #[test]
    fn bubble_goes_above_the_anchor_when_it_fits_else_under_it() {
        assert_eq!(
            bubble(point(200.0, 300.0)),
            BubblePlace {
                left: 150.0,
                top: 180.0,
                below: false,
                tip_x: 50.0
            }
        );
        let below = bubble(point(200.0, 60.0));
        assert!(below.below);
        assert!((below.top - 80.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bubble_stays_in_the_bounds_and_its_tip_stays_on_the_anchor() {
        let right = bubble(point(395.0, 300.0));
        assert!((right.left - 200.0).abs() < f64::EPSILON);
        assert!((right.tip_x - 184.0).abs() < f64::EPSILON);
        let left = bubble(point(5.0, 300.0));
        assert!(left.left.abs() < f64::EPSILON);
        assert!((left.tip_x - 16.0).abs() < f64::EPSILON);
    }

    fn part(text: &str, caps: bool) -> CapsPart {
        CapsPart {
            text: text.to_owned(),
            caps,
        }
    }

    #[test]
    fn split_caps_marks_whole_words_of_capitals_also_short_ones() {
        assert_eq!(
            split_caps("¡Bienvenido a LUCASIO, señor Jones! OK ÁGUILA"),
            [
                part("¡Bienvenido a ", false),
                part("LUCASIO", true),
                part(", señor Jones! ", false),
                part("OK ÁGUILA", true),
            ]
        );
        assert_eq!(
            split_caps("A veces SI. Y LA"),
            [
                part("A veces ", false),
                part("SI", true),
                part(". ", false),
                part("Y LA", true)
            ]
        );
        assert_eq!(split_caps("ABCdef"), [part("ABCdef", false)]);
        assert_eq!(split_caps(""), []);
    }

    #[test]
    fn split_caps_skips_runs_next_to_other_letters() {
        assert_eq!(
            split_caps("xABC DEF"),
            [part("xABC ", false), part("DEF", true)]
        );
        assert_eq!(split_caps("ÑANDÚ"), [part("ÑANDÚ", true)]);
    }

    #[test]
    fn caps_runs_join_words_with_only_spaces_between() {
        let runs = |text: &str| -> Vec<String> {
            caps_runs(text)
                .into_iter()
                .map(|run| text[run].to_owned())
                .collect()
        };
        assert_eq!(runs("un valioso CRÁNEO DE CRISTAL."), ["CRÁNEO DE CRISTAL"]);
        assert_eq!(runs("una LATA GASOLINA"), ["LATA GASOLINA"]);
        assert_eq!(runs("ARCO Y FLECHA"), ["ARCO Y FLECHA"]);
        assert_eq!(runs("LUCASIO y JONES"), ["LUCASIO", "JONES"]);
        assert_eq!(runs("LUCASIO, JONES"), ["LUCASIO", "JONES"]);
        assert_eq!(runs("ABC DE xyz"), ["ABC DE"]);
        assert_eq!(runs("ABC DE FG HIJ"), ["ABC DE FG HIJ"]);
    }

    #[test]
    fn scroll_from_lines_maps_the_core_lines_to_the_box_scroll() {
        let cases = [
            ((0.0, 4.0, 120.0), 0.0),
            ((2.0, 4.0, 120.0), 60.0),
            ((9.0, 4.0, 120.0), 120.0),
            ((3.0, 0.0, 120.0), 0.0),
        ];
        for ((scroll, last, max), expected) in cases {
            let got = scroll_from_lines(scroll, last, max);
            assert!(
                (got - expected).abs() < f64::EPSILON,
                "{got} is not {expected}"
            );
        }
    }
}
