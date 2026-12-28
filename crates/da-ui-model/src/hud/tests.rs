//! Model tests of the HUD: hit regions in the safe area and off the clear view, a name for
//! each actionable accessibility node, valid scenes, and the id to target map.

use super::*;
use crate::a11y::A11yNode;
use crate::hit::HitShape;
use crate::input::prompts::{LegendItem, PromptSymbol};
use crate::input::symbols::{KeyCap, MouseSymbol};
use crate::layout::{Viewport, compute_layout};
use crate::{Paint, Rgba, Scene, Shape, TextStyle};

/// Text widths of half an em for each letter; symbols are 20 × 20 CSS px.
pub struct FakePainter;

impl TextMeasure for FakePainter {
    #[expect(clippy::cast_precision_loss, reason = "short test texts")]
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        text.chars().count() as f32 * style.size_px * 0.5
    }
}

impl HudPainter for FakePainter {
    fn symbol_size(&self, _symbol: &Symbol, scale: f32) -> (f32, f32) {
        (20.0 * scale, 20.0 * scale)
    }

    fn symbol(&self, _symbol: &Symbol, rect: RectF, _scale: f32) -> Vec<DrawItem> {
        vec![DrawItem::Fill {
            shape: Shape::Rect(rect),
            paint: Paint::Solid(Rgba::rgb(1, 2, 3)),
        }]
    }
}

pub fn sample_state() -> HudState {
    let item = |tile, name: &str, kind| HudItem {
        tile,
        name: name.to_owned(),
        kind,
    };
    let keys = |text: &str| PromptSymbol::Keys(vec![vec![KeyCap::Text(text.to_owned())]]);
    HudState {
        health_level: 1,
        health_points: 30,
        weapon: Some(item(510, "Whip", ItemKind::Weapon)),
        items: (0..12)
            .map(|i| {
                // An item with no name gets a fallback accessible name.
                let name = if i == 3 {
                    String::new()
                } else {
                    format!("Item number {i}")
                };
                item(500 + i, &name, ItemKind::Other)
            })
            .collect(),
        selected: Some(2),
        legend: vec![
            LegendItem {
                symbol: PromptSymbol::Mouse(MouseSymbol::Left),
                text: "Walk",
            },
            LegendItem {
                symbol: keys("Space"),
                text: "Attack",
            },
        ],
        map_prompt: Some(keys("M")),
        journal_prompt: Some(keys("J")),
        continue_prompt: Some(keys("Space")),
        map_available: true,
        paused: true,
        bubble: Some(BubbleState {
            text: "Find the AMULET of the old temple.\nThen come back.".into(),
            anchor_x: 144,
            anchor_y: 144,
            scroll: 0,
            last_scroll: 0,
        }),
        debug_zone: Some(42),
        ..HudState::default()
    }
}

/// Viewports of the device table of `layout` and the reference screenshots.
fn viewports() -> Vec<Viewport> {
    vec![
        Viewport::new(1440.0, 900.0, 1.0),
        Viewport::new(1366.0, 638.0, 1.0),
        Viewport::new(692.0, 384.0, 1.0),
        Viewport::new(1920.0, 1080.0, 1.25),
        Viewport::new(390.0, 844.0, 3.0).with_touch(true),
        Viewport::new(844.0, 390.0, 3.0).with_touch(true),
        Viewport::new(820.0, 1180.0, 2.0).with_touch(true),
        Viewport::new(1180.0, 820.0, 2.0).with_touch(true),
        Viewport::new(375.0, 667.0, 2.0).with_touch(true),
        Viewport::new(1440.0, 900.0, 2.0).with_touch(true),
    ]
}

fn rect_of(shape: &HitShape) -> crate::IntRect {
    match *shape {
        HitShape::Rect(rect) => rect,
        HitShape::Circle { center, radius }
        | HitShape::Sector {
            center,
            outer_radius: radius,
            ..
        } => RectF::new(
            center.x - radius,
            center.y - radius,
            2.0 * radius,
            2.0 * radius,
        )
        .round_out(),
    }
}

/// The regions that may lie on the clear view: the view, the bubble that points into it, and
/// the badge of the pause in its middle.
fn over_view_allowed(id: WidgetId) -> bool {
    matches!(id, widget_id::VIEW | widget_id::BUBBLE | widget_id::PAUSED)
}

#[test]
fn hits_stay_in_the_safe_area_and_off_the_clear_view() {
    for viewport in viewports() {
        let layout = compute_layout(viewport);
        assert!(layout.is_supported(), "{viewport:?}");
        let out = build(&sample_state(), &layout, &FakePainter);
        let safe = viewport.safe_box().to_device(viewport.dpr);
        let view = layout.rects.view.expect("a view").to_device(viewport.dpr);
        assert!(out.hits.len() > 1, "hits at {viewport:?}");
        for hit in &out.hits {
            let rect = rect_of(&hit.shape);
            if hit.id != widget_id::BUBBLE {
                assert_eq!(
                    rect.intersection(&safe),
                    Some(rect),
                    "{:?} out of the safe area at {viewport:?}",
                    hit.id
                );
            }
            if !over_view_allowed(hit.id) {
                assert!(
                    !rect.intersects(&view),
                    "{:?} over the clear view at {viewport:?}",
                    hit.id
                );
            }
        }
    }
}

fn walk(nodes: &[A11yNode], seen: &mut Vec<WidgetId>) {
    for node in nodes {
        if node.clickable || node.focusable {
            assert!(
                node.name.as_deref().is_some_and(|name| !name.is_empty()),
                "{:?} has no name",
                node.id
            );
        }
        assert!(!seen.contains(&node.id), "{:?} twice", node.id);
        seen.push(node.id);
        walk(&node.children, seen);
    }
}

#[test]
fn each_actionable_node_has_a_name_and_ids_are_unique() {
    for viewport in viewports() {
        let layout = compute_layout(viewport);
        let out = build(&sample_state(), &layout, &FakePainter);
        walk(&out.a11y, &mut Vec::new());
        for hit in &out.hits {
            if hit.focus.is_some() {
                assert!(target(hit.id).is_some(), "{:?} has no target", hit.id);
            }
        }
    }
}

fn find_live(nodes: &[A11yNode], live: &mut Vec<WidgetId>) {
    for node in nodes {
        if node.live.is_some() {
            live.push(node.id);
        }
        find_live(&node.children, live);
    }
}

#[test]
fn a_long_bubble_gives_the_px_of_one_scroll_line_of_the_core() {
    let layout = compute_layout(Viewport::new(390.0, 844.0, 3.0).with_touch(true));
    let mut state = sample_state();
    let short = build(&state, &layout, &FakePainter);
    assert_eq!(short.bubble_step, None, "a bubble that does not scroll");
    let bubble = state.bubble.as_mut().expect("a bubble");
    bubble.text = "word ".repeat(200);
    bubble.last_scroll = 40;
    let long = build(&state, &layout, &FakePainter);
    let step = long.bubble_step.expect("a scrolling bubble");
    // 7 lines show; the rest scrolls in 40 steps of the core.
    let line = 15.0 * 1.4 * 3.0;
    let hidden = u16::try_from(long.bubble_lines - 7).expect("a few lines");
    let max_scroll = f32::from(hidden) * line;
    assert!(
        (step - max_scroll / 40.0).abs() < 1.0,
        "{step} {max_scroll}"
    );
}

#[test]
fn the_bubble_and_paused_are_live() {
    let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
    let out = build(&sample_state(), &layout, &FakePainter);
    let mut live = Vec::new();
    find_live(&out.a11y, &mut live);
    assert!(live.contains(&widget_id::BUBBLE_TEXT));
    assert!(live.contains(&widget_id::PAUSED));
}

#[test]
fn scenes_are_valid_and_part_ids_unique() {
    for viewport in viewports() {
        let layout = compute_layout(viewport);
        let mut state = sample_state();
        state.drag = Some(DragState {
            item: 0,
            at: PointF::new(10.0, 10.0),
            over_weapon: false,
        });
        let out = build(&state, &layout, &FakePainter);
        let scene = Scene {
            width: 1,
            height: 1,
            parts: out.parts,
        };
        assert_eq!(scene.check(), Ok(()), "{viewport:?}");
    }
}

#[test]
fn targets_of_items() {
    assert_eq!(
        target(WidgetId(widget_id::ITEM_FIRST.0 + 5)),
        Some(HudTarget::Item(5))
    );
    assert_eq!(target(widget_id::TITLE), None);
}

#[test]
fn too_small_has_its_button() {
    let viewport = Viewport::new(500.0, 300.0, 2.0);
    let out = build_too_small(&viewport, &FakePainter);
    assert_eq!(out.hits.len(), 1);
    assert_eq!(target(out.hits[0].id), Some(HudTarget::ContinueSmaller));
    walk(&out.a11y, &mut Vec::new());
}

#[test]
fn tile_sources_are_in_the_atlas() {
    assert_eq!(tile_source(0), crate::IntRect::new(0, 0, 32, 32));
    assert_eq!(tile_source(65), crate::IntRect::new(32, 32, 32, 32));
}

/// In the narrow three columns (692 × 384) the Map and Journal buttons are in the left
/// column under the title, and take mouse clicks.
#[test]
fn map_and_journal_buttons_are_in_the_left_column_at_692_by_384() {
    let layout = compute_layout(Viewport::new(692.0, 384.0, 1.0));
    let column = layout.rects.side_columns[0].to_device(1.0);
    let state = HudState {
        input: crate::input::detect::InputKind::Mouse,
        map_prompt: None,
        journal_prompt: None,
        ..sample_state()
    };
    let out = build(&state, &layout, &FakePainter);
    for (id, wanted) in [
        (widget_id::MAP_BUTTON, HudTarget::MapButton),
        (widget_id::JOURNAL_BUTTON, HudTarget::JournalButton),
    ] {
        let region = out
            .hits
            .iter()
            .find(|hit| hit.id == id)
            .expect("a hit region for the row");
        let rect = rect_of(&region.shape);
        assert!(
            rect.intersection(&column) == Some(rect),
            "{id:?} in the left column"
        );
        assert_eq!(target(id), Some(wanted));
    }
}

/// The number in the health ring has the middle of its capitals in the middle of the ring,
/// as button labels ([`crate::theme::CAPS_DROP_EM`]).
#[test]
fn badge_numbers_are_centered_on_their_capitals() {
    let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
    let out = build(&sample_state(), &layout, &FakePainter);
    let health = out
        .parts
        .iter()
        .find(|part| part.id == part_id::HEALTH)
        .expect("a health part");
    let ring = health
        .items
        .iter()
        .find_map(|item| match item {
            DrawItem::Stroke {
                shape: Shape::Ellipse(rect),
                ..
            } => Some(*rect),
            _ => None,
        })
        .expect("the ring");
    let number = health
        .items
        .iter()
        .find_map(|item| match item {
            // Tabular digits: one text for each digit of 90.
            DrawItem::Text(line) if line.spans[0].text == "9" => Some(line),
            _ => None,
        })
        .expect("the first digit of the percent");
    let size = number.spans[0].style.size_px;
    let line_mid = number.origin.y + size * draw::LINE_HEIGHT_EM / 2.0;
    let caps_mid = line_mid - size * crate::theme::CAPS_DROP_EM;
    assert!(
        (caps_mid - ring.center().y).abs() < 0.01,
        "capitals at {caps_mid}, ring at {}",
        ring.center().y
    );
}

/// The use hint as drawn: "Use" or "Use item", whether an item picture follows it, the item
/// name when it follows (after the picture), and whether the hint is dimmed.
struct UseHint {
    text: String,
    picture: bool,
    name: Option<String>,
    dimmed: bool,
}

fn use_hint(state: &HudState, viewport: Viewport) -> UseHint {
    let layout = compute_layout(viewport);
    let out = build(state, &layout, &FakePainter);
    for part in &out.parts {
        let items = &part.items;
        let Some(index) = items.iter().position(|item| {
            matches!(item, DrawItem::Text(line) if matches!(line.spans[0].text.as_str(), "Use" | "Equip" | "Take" | "Use item"))
        }) else {
            continue;
        };
        let DrawItem::Text(line) = &items[index] else {
            unreachable!()
        };
        let name = items[index + 1..]
            .iter()
            .find(|item| !matches!(item, DrawItem::Image(_)))
            .and_then(|item| match item {
                DrawItem::Text(line) => Some(line.spans[0].text.clone()),
                _ => None,
            });
        let dimmed = matches!(
            items[..index].iter().rev().find(|item| matches!(item, DrawItem::PushLayer(_) | DrawItem::PopLayer)),
            Some(DrawItem::PushLayer(layer)) if layer.opacity < 255
        );
        return UseHint {
            text: line.spans[0].text.clone(),
            picture: matches!(items.get(index + 1), Some(DrawItem::Image(_))),
            name,
            dimmed,
        };
    }
    panic!("no use hint at {viewport:?}");
}

fn use_hint_viewports() -> Vec<(InputKind, Viewport)> {
    vec![
        (InputKind::Keyboard, Viewport::new(1440.0, 900.0, 1.0)),
        (InputKind::Gamepad, Viewport::new(692.0, 384.0, 1.0)),
        (InputKind::Mouse, Viewport::new(1366.0, 638.0, 1.0)),
        (
            InputKind::Touch,
            Viewport::new(1440.0, 900.0, 2.0).with_touch(true),
        ),
        (
            InputKind::Touch,
            Viewport::new(390.0, 844.0, 3.0).with_touch(true),
        ),
    ]
}

fn with_selected_name(input: InputKind, name: &str) -> HudState {
    let mut state = HudState {
        input,
        ..sample_state()
    };
    state.items[2].name = name.to_owned();
    state
}

#[test]
fn the_use_hint_names_the_selected_item_when_it_fits() {
    for (input, viewport) in use_hint_viewports() {
        let state = with_selected_name(input, "ROPE");
        let hint = use_hint(&state, viewport);
        assert_eq!(hint.text, "Use", "{input:?}");
        assert!(hint.picture, "{input:?}");
        assert_eq!(hint.name.as_deref(), Some("ROPE"), "{input:?}");
        assert!(!hint.dimmed, "{input:?}");
    }
}

/// Answer A9 of the open questions: the use hint names what the use does.
#[test]
fn the_use_hint_says_equip_for_a_weapon_and_take_for_a_consumable() {
    for (kind, verb) in [
        (ItemKind::Weapon, "Equip"),
        (ItemKind::Consumable, "Take"),
        (ItemKind::Other, "Use"),
    ] {
        for (input, viewport) in use_hint_viewports() {
            let mut state = with_selected_name(input, "ROPE");
            state.items[2].kind = kind;
            assert_eq!(use_hint(&state, viewport).text, verb, "{input:?}");
        }
    }
}

#[test]
fn the_use_hint_keeps_the_picture_when_the_name_does_not_fit() {
    let long = "A VERY LONG ITEM NAME ".repeat(8);
    for (input, viewport) in use_hint_viewports() {
        let state = with_selected_name(input, &long);
        let hint = use_hint(&state, viewport);
        assert_eq!(hint.text, "Use", "{input:?}");
        assert!(hint.picture, "{input:?}");
        assert_ne!(hint.name.as_deref(), Some(long.as_str()), "{input:?}");
        assert!(!hint.dimmed, "{input:?}");
    }
}

#[test]
fn the_use_hint_with_no_selection_is_use_item_dimmed_for_keys_only() {
    for (input, viewport) in use_hint_viewports() {
        let state = HudState {
            input,
            selected: None,
            ..sample_state()
        };
        let hint = use_hint(&state, viewport);
        assert_eq!(hint.text, "Use item", "{input:?}");
        assert!(!hint.picture, "{input:?}");
        let keys = matches!(input, InputKind::Keyboard | InputKind::Gamepad);
        assert_eq!(hint.dimmed, keys, "{input:?}");
    }
}

/// The ✕ of the speech bubble shows for touch only; the keyboard and the
/// gamepad have the Continue prompt (answer A55). The hit region and the accessibility node
/// follow the button.
#[test]
fn the_bubble_has_no_close_button_for_any_input() {
    fn has_node(node: &A11yNode, id: WidgetId) -> bool {
        node.id == id || node.children.iter().any(|child| has_node(child, id))
    }
    let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
    for input in [
        InputKind::Keyboard,
        InputKind::Mouse,
        InputKind::Gamepad,
        InputKind::Touch,
    ] {
        let out = build(
            &HudState {
                input,
                ..sample_state()
            },
            &layout,
            &FakePainter,
        );
        let bubble_hits = out
            .hits
            .iter()
            .filter(|hit| hit.id == widget_id::BUBBLE)
            .count();
        assert_eq!(bubble_hits, 1, "{input:?}: only the bubble itself");
        assert!(
            out.a11y
                .iter()
                .any(|node| has_node(node, widget_id::BUBBLE_CONTINUE)),
            "{input:?}: Continue"
        );
        let bubble = out
            .a11y
            .iter()
            .find(|node| node.id == widget_id::BUBBLE)
            .expect("the bubble node");
        assert!(bubble.modal, "A16: modal for screen readers");
    }
}

/// A text with [`draw::CLOSE_ICON`] draws the text before and after it, and the close icon
/// in its place (two crossed lines in the color of the text); the width counts the icon.
#[test]
fn the_close_icon_is_drawn_inline_in_a_text() {
    let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
    let ctx = draw::Ctx::new(&layout, &FakePainter);
    let color = Rgba::rgb(9, 8, 7);
    let text = draw::Text::new(
        &ctx,
        "Click the ✕ to close",
        crate::theme::FontRole::Ui,
        14.0,
        color,
    );
    let mut items = Vec::new();
    let end = ctx.icon_text(&mut items, 10.0, 50.0, text);
    let words: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            DrawItem::Text(line) => Some(line.spans[0].text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(words, ["Click the ", " to close"]);
    let icons = items
        .iter()
        .filter(|item| {
            matches!(item, DrawItem::Stroke { stroke, .. } if stroke.paint == Paint::Solid(color))
        })
        .count();
    assert_eq!(icons, 1);
    assert!((end - 10.0 - ctx.icon_text_width(&text)).abs() < 0.01);
}

#[test]
fn the_item_placeholder_of_the_bubble_shows_the_item_picture_and_name() {
    let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
    let mut state = sample_state();
    let texts = |state: &HudState| -> Vec<String> {
        build(state, &layout, &FakePainter)
            .parts
            .iter()
            .flat_map(|part| &part.items)
            .filter_map(|item| match item {
                DrawItem::Text(line) => {
                    Some(line.spans.iter().map(|span| span.text.as_str()).collect())
                }
                DrawItem::Image(image) if image.texture == crate::TextureId::Tiles => {
                    Some(format!("[{:?}]", image.source))
                }
                _ => None,
            })
            .collect()
    };
    let bubble = state.bubble.as_mut().unwrap();
    bubble.text = crate::mention::mark(
        "Tienes un ¢?",
        Some(&crate::mention::Mention::new(Some(510), |_| "Lata".into())),
        &|_| None,
        &[],
    );
    let known = texts(&state);
    let at = known.iter().position(|text| text == "Tienes un ").unwrap();
    assert_eq!(known[at + 1], format!("[{:?}]", tile_source(510)));
    assert_eq!(known[at + 2], "LATA");
    assert_eq!(known[at + 3], "?");

    let bubble = state.bubble.as_mut().unwrap();
    bubble.text = crate::mention::mark(
        "Tienes un ¢?",
        Some(&crate::mention::Mention::new(None, |_| unreachable!())),
        &|_| None,
        &[],
    );
    let unknown = texts(&state);
    let at = unknown
        .iter()
        .position(|text| text == "Tienes un ")
        .unwrap();
    assert_eq!(unknown[at + 1..at + 4], ["?", "SOMETHING", "?"]);
}

/// A found item makes the Attack button "Take", also with no weapon (the user,
/// 2026-12-13); with no weapon and nothing else it is off.
#[test]
fn the_attack_button_mode_follows_the_game() {
    use crate::hud::AttackMode::{self, Attack, Continue, Off, Push, Take};
    let mode = |text, found_item, pushes, weapon| {
        AttackMode::first(&[
            (text, Continue),
            (found_item, Take),
            (pushes, Push),
            (weapon, Attack),
        ])
    };
    assert_eq!(mode(false, true, false, false), Take);
    assert_eq!(mode(true, true, false, true), Continue);
    assert_eq!(mode(false, false, true, false), Push);
    assert_eq!(mode(false, false, false, true), Attack);
    assert_eq!(mode(false, false, false, false), Off);
}

/// A selected weapon shows in the weapon box as the weapon to equip, with the way to equip
/// it: the use prompt for keys and a gamepad, a drag for a mouse and touch.
#[test]
fn a_selected_weapon_shows_in_the_weapon_box_with_the_way_to_equip_it() {
    let texts = |state: &HudState| {
        let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
        let out = build(state, &layout, &FakePainter);
        let part = out
            .parts
            .iter()
            .find(|part| part.id == part_id::HEALTH)
            .expect("the health part");
        let symbols = part
            .items
            .iter()
            .filter(|item| matches!(item, DrawItem::Fill { paint: Paint::Solid(color), .. } if *color == Rgba::rgb(1, 2, 3)))
            .count();
        let words: Vec<String> = part
            .items
            .iter()
            .filter_map(|item| match item {
                DrawItem::Text(line) => Some(line.spans[0].text.to_lowercase()),
                _ => None,
            })
            .collect();
        (words, symbols)
    };
    let enter = PromptSymbol::Keys(vec![vec![KeyCap::Text("Enter".to_owned())]]);
    for (input, label) in [
        (InputKind::Mouse, "weapon · drag here to equip"),
        (InputKind::Touch, "weapon · drag here to equip"),
        (InputKind::Keyboard, "weapon ·"),
        (InputKind::Gamepad, "weapon ·"),
    ] {
        let mut state = HudState {
            input,
            ..sample_state()
        };
        state.items[2].kind = ItemKind::Weapon;
        state.items[2].name = "Knife".to_owned();
        state.item_prompts.use_item = Some(enter.clone());
        let (words, symbols) = texts(&state);
        let at = words
            .iter()
            .position(|word| word.starts_with("weapon"))
            .expect("the label");
        assert_eq!(
            words[at..at + 2],
            [label, "knife"][..],
            "{input:?}: {words:?}"
        );
        let keys = matches!(input, InputKind::Keyboard | InputKind::Gamepad);
        assert_eq!(
            words.last().map(String::as_str) == Some("to equip"),
            keys,
            "{input:?}"
        );
        assert_eq!(symbols, usize::from(keys), "{input:?}");

        state.items[2].kind = ItemKind::Other;
        let (words, _) = texts(&state);
        assert!(words.contains(&"whip".to_owned()), "{input:?}: {words:?}");
    }
}

/// A title art for the tests: one fill of its place.
fn test_art(place: RectF, _: crate::skin::Skin) -> Vec<DrawItem> {
    vec![DrawItem::Fill {
        shape: Shape::Rect(place),
        paint: Paint::Solid(Rgba::rgb(9, 8, 7)),
    }]
}

#[test]
fn the_title_shows_the_name_as_text_without_art_and_the_art_in_its_room() {
    let art = TitleArt {
        size: |_| (4.0, 1.0),
        draw: test_art,
        notice: "",
    };
    for viewport in viewports() {
        let layout = compute_layout(viewport);
        let title_items = |state: &HudState| {
            build(state, &layout, &FakePainter)
                .parts
                .into_iter()
                .find(|part| part.id == part_id::TITLE)
                .map(|part| part.items)
        };
        let Some(text_items) = title_items(&sample_state()) else {
            continue;
        };
        let name: Vec<String> = text_items
            .iter()
            .filter_map(|item| match item {
                DrawItem::Text(line) => Some(line.spans[0].text.to_lowercase()),
                _ => None,
            })
            .filter(|text| text.contains("desktop") || text.contains("stories"))
            .collect();
        assert_eq!(
            name.join(" "),
            title::GAME_NAME.to_lowercase(),
            "{viewport:?}"
        );

        let with_art = HudState {
            title_art: Some(art),
            ..sample_state()
        };
        let art_items = title_items(&with_art).expect("the title");
        let place = art_items
            .iter()
            .find_map(|item| match item {
                DrawItem::Fill {
                    shape: Shape::Rect(rect),
                    paint: Paint::Solid(color),
                } if *color == Rgba::rgb(9, 8, 7) => Some(*rect),
                _ => None,
            })
            .expect("the art");
        assert!(
            (place.width / place.height - 4.0).abs() < 0.01,
            "{viewport:?}"
        );
        assert!(
            !art_items
                .iter()
                .any(|item| matches!(item, DrawItem::Text(line)
                if line.spans[0].text.to_lowercase().contains("stories"))),
            "{viewport:?}: no name text with the art"
        );
    }
}

/// The kept parts follow each change of the weapon charge, of the health and of its roll, in
/// each layout: the compact portrait layout shows the health in the inventory head too.
#[test]
fn kept_parts_follow_the_health_and_the_charge_in_each_layout() {
    for viewport in viewports() {
        let layout = compute_layout(viewport);
        let mut cache = HudCache::default();
        let mut state = sample_state();
        let step_of_charge = |step: u8| Some((30 - 5 * u16::from(step), 30));
        for step in 0..6u8 {
            state.weapon_charge = step_of_charge(step);
            let kept = build_kept(&state, &layout, &FakePainter, &mut cache);
            assert_eq!(kept, build(&state, &layout, &FakePainter), "charge {step}");
        }
        for step in 0..6u8 {
            state.health_points = 30 + i16::from(step) * 5;
            state.health_roll = Some(roller::HealthRoll {
                from: 20,
                progress: f32::from(step) / 6.0,
            });
            let kept = build_kept(&state, &layout, &FakePainter, &mut cache);
            assert_eq!(
                kept,
                build(&state, &layout, &FakePainter),
                "{:?}, step {step}",
                layout.kind
            );
        }
    }
}
