//! Model tests of the map screen: selection moves (keys, gamepad with repeat, pointer),
//! details, the bubble content, "Read in People" and the accessibility names, with a small
//! fake world map.

use da_engine::generator::Point;
use da_frontend::{CellMark, MapCell};

use super::*;
use crate::hud::{HudPainter, Symbol};
use crate::layout::{Viewport, compute_layout};
use crate::{TextMeasure, TextStyle};

/// Text widths of half an em for each letter; symbols are 20 × 20 CSS px.
struct FakePainter;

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

    fn symbol(&self, _symbol: &Symbol, _rect: RectF, _scale: f32) -> Vec<DrawItem> {
        Vec::new()
    }
}

fn zone_cell(zone: u16) -> MapCell {
    MapCell {
        zone: Some(zone),
        kind: Some(1),
        visited: true,
        mark: Some(CellMark::Plain),
        locator_tile: None,
        text: None,
        needed_item: None,
        people: Vec::new(),
    }
}

/// Zones at 22 (hero, town), 23 (puzzle with a needed item and a person), 25 (not
/// visited), 42 (plain, visited), 66 (plain).
fn fake_map() -> MapOverview {
    let mut cells: Vec<MapCell> = (0..SIDE * SIDE)
        .map(|_| MapCell {
            zone: None,
            visited: false,
            mark: None,
            ..zone_cell(0)
        })
        .collect();
    cells[22] = MapCell {
        mark: Some(CellMark::Town),
        text: Some("Lucasio".to_owned()),
        ..zone_cell(10)
    };
    cells[23] = MapCell {
        mark: Some(CellMark::Puzzle { solved: false }),
        text: Some("necesita una pieza...".to_owned()),
        needed_item: Some(441),
        people: vec![812],
        ..zone_cell(11)
    };
    cells[25] = MapCell {
        visited: false,
        mark: Some(CellMark::Unvisited),
        people: vec![813],
        ..zone_cell(12)
    };
    cells[42] = zone_cell(13);
    cells[66] = zone_cell(14);
    MapOverview {
        cells,
        hero: Point { x: 2, y: 2 },
        has_map: true,
    }
}

fn layout() -> Layout {
    compute_layout(Viewport::new(1440.0, 900.0, 1.0))
}

fn build_with(screen: &mut MapScreen, map: &MapOverview, input: InputKind) -> MapOut {
    let layout = layout();
    let prompts = map_prompts(
        input,
        &BindingTable::default(),
        PadFamily::Xbox,
        KeyStyle::Names,
    );
    screen.build(&MapView {
        layout: &layout,
        painter: &FakePainter,
        map,
        input,
        prompts: &prompts,
        miniatures: false,
        terrain: &|zone| {
            Some(if zone % 2 == 0 {
                Terrain::Forest
            } else {
                Terrain::Sand
            })
        },
        item_name: &|tile| format!("Item {tile}"),
    })
}

fn build(screen: &mut MapScreen, map: &MapOverview) -> MapOut {
    build_with(screen, map, InputKind::Keyboard)
}

fn press(screen: &mut MapScreen, code: KeyCode) -> MapInput {
    screen.key(&ScreenKey::down(code), &BindingTable::default())
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

#[test]
fn the_selection_starts_on_the_hero_and_moves_with_the_arrows_and_the_walk_keys() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    let out = build(&mut screen, &map);
    assert_eq!(screen.focus(), Some(22));
    assert_eq!(out.focus, Some(cell_id(22)));
    assert_eq!(press(&mut screen, KeyCode::ArrowRight), MapInput::Used);
    assert_eq!(screen.focus(), Some(23));
    // D walks right: the next zone on the row is 25.
    assert_eq!(press(&mut screen, KeyCode::KeyD), MapInput::Used);
    assert_eq!(screen.focus(), Some(25));
    // S walks down: 42 is off the column by 3 and down by 2; 66 is nearer on the score.
    press(&mut screen, KeyCode::KeyA);
    press(&mut screen, KeyCode::KeyA);
    assert_eq!(screen.focus(), Some(22));
    press(&mut screen, KeyCode::KeyS);
    assert_eq!(screen.focus(), Some(42));
    // No zone above row 0 of column 2: the selection stays.
    press(&mut screen, KeyCode::KeyW);
    press(&mut screen, KeyCode::KeyW);
    assert_eq!(screen.focus(), Some(22));
    // A key that the map does not use goes on.
    assert_eq!(press(&mut screen, KeyCode::KeyM), MapInput::Unused);
}

#[test]
fn enter_and_e_open_the_details_and_esc_closes_them_then_the_map() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    build(&mut screen, &map);
    assert_eq!(press(&mut screen, KeyCode::Enter), MapInput::Used);
    assert!(screen.details());
    assert_eq!(press(&mut screen, KeyCode::KeyE), MapInput::Used);
    assert!(!screen.details());
    press(&mut screen, KeyCode::KeyE);
    assert_eq!(press(&mut screen, KeyCode::Escape), MapInput::Used);
    assert!(!screen.details());
    assert_eq!(press(&mut screen, KeyCode::KeyQ), MapInput::Close);
    // A move closes the details.
    press(&mut screen, KeyCode::Enter);
    press(&mut screen, KeyCode::ArrowRight);
    assert!(!screen.details());
    // The repeat of a key does not open the details.
    let repeat = ScreenKey {
        repeat: true,
        ..ScreenKey::down(KeyCode::Enter)
    };
    assert_eq!(
        screen.key(&repeat, &BindingTable::default()),
        MapInput::Unused
    );
}

#[test]
fn the_bubble_shows_the_title_the_needed_item_the_people_and_read_in_people() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    build(&mut screen, &map);
    press(&mut screen, KeyCode::ArrowRight);
    press(&mut screen, KeyCode::Enter);
    let out = build(&mut screen, &map);
    let bubble = find(&out.node, ids::BUBBLE).expect("the bubble node");
    assert_eq!(bubble.name.as_deref(), Some("Something to do"));
    let text = find(bubble, ids::BUBBLE_TEXT).expect("the item line");
    assert_eq!(text.name.as_deref(), Some("necesita Item 441"));
    let people = find(bubble, ids::BUBBLE_PEOPLE).expect("the people");
    assert_eq!(people.name.as_deref(), Some("People here: 1 person"));
    assert!(find(bubble, ids::READ).is_some());
    assert!(find(bubble, ids::BUBBLE_HERE).is_none());
    // The keyboard has the prompt "Close", not the close button.
    assert!(find(bubble, ids::BUBBLE_CLOSE).is_none());
    assert_eq!(out.tiles, vec![441, 812]);
    assert!(out.hits.iter().any(|region| region.id == ids::READ));
    assert_eq!(
        press(&mut screen, KeyCode::KeyF),
        MapInput::ReadInPeople { zone: 11 }
    );
    assert_eq!(screen.click(ids::READ), MapInput::ReadInPeople { zone: 11 });
}

#[test]
fn the_hero_bubble_has_the_original_text_and_no_read_in_people_without_people() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    build(&mut screen, &map);
    press(&mut screen, KeyCode::Enter);
    let out = build_with(&mut screen, &map, InputKind::Mouse);
    let bubble = find(&out.node, ids::BUBBLE).expect("the bubble node");
    assert_eq!(bubble.name.as_deref(), Some("Start town"));
    assert_eq!(
        find(bubble, ids::BUBBLE_TEXT).and_then(|n| n.name.as_deref()),
        Some("Lucasio")
    );
    assert_eq!(
        find(bubble, ids::BUBBLE_HERE).and_then(|n| n.name.as_deref()),
        Some(HERE_TEXT_FOR_TESTS)
    );
    assert!(find(bubble, ids::READ).is_none());
    assert!(find(bubble, ids::BUBBLE_CLOSE).is_some());
    assert_eq!(press(&mut screen, KeyCode::KeyF), MapInput::Unused);
    assert_eq!(screen.click(ids::BUBBLE_CLOSE), MapInput::Used);
    assert!(!screen.details());
}

const HERE_TEXT_FOR_TESTS: &str = crate::map::HERE_TEXT;

#[test]
fn a_place_that_is_not_visited_shows_no_people_and_no_read_in_people() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    build(&mut screen, &map);
    screen.click(cell_id(25));
    assert!(screen.details());
    let out = build(&mut screen, &map);
    let bubble = find(&out.node, ids::BUBBLE).expect("the bubble node");
    assert_eq!(bubble.name.as_deref(), Some("Not visited yet"));
    assert!(find(bubble, ids::BUBBLE_PEOPLE).is_none());
    assert!(find(bubble, ids::READ).is_none());
    assert_eq!(out.tiles, Vec::<u16>::new());
    assert_eq!(screen.read(), MapInput::Unused);
}

#[test]
fn the_gamepad_selects_with_repeat_and_uses_a_b_and_x() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    build(&mut screen, &map);
    let right = Control::Gamepad(GamepadButton::DPadRight);
    let ms = Duration::from_millis;
    assert_eq!(screen.pad_down(right, ms(1000)), MapInput::Used);
    assert_eq!(screen.focus(), Some(23));
    assert_eq!(screen.tick(ms(1300)), MapInput::Unused);
    assert_eq!(screen.tick(ms(1380)), MapInput::Used);
    assert_eq!(screen.focus(), Some(25));
    assert_eq!(screen.tick(ms(1450)), MapInput::Unused);
    assert_eq!(screen.tick(ms(1510)), MapInput::Used);
    // 66 is one column to the right and four rows down: the nearest zone on that side.
    assert_eq!(screen.focus(), Some(66));
    assert_eq!(screen.pad_up(right, ms(1520)), MapInput::Used);
    assert_eq!(screen.tick(ms(2000)), MapInput::Unused);
    assert_eq!(screen.focus(), Some(66));
    for (direction, cell) in [(Direction8::Up, 25), (Direction8::Left, 23)] {
        let stick = Control::Stick(Stick::Left, direction);
        screen.pad_down(stick, ms(3000));
        assert_eq!(screen.focus(), Some(cell));
        screen.pad_up(stick, ms(3010));
    }
    let south = Control::Gamepad(GamepadButton::South);
    assert_eq!(screen.pad_down(south, ms(3100)), MapInput::Used);
    assert!(screen.details());
    assert_eq!(
        screen.pad_down(Control::Gamepad(GamepadButton::West), ms(3200)),
        MapInput::ReadInPeople { zone: 11 }
    );
    let east = Control::Gamepad(GamepadButton::East);
    assert_eq!(screen.pad_down(east, ms(3300)), MapInput::Used);
    assert!(!screen.details());
    assert_eq!(screen.pad_down(east, ms(3400)), MapInput::Close);
}

#[test]
fn the_mouse_selects_on_move_and_a_click_opens_and_closes_the_details() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    let out = build_with(&mut screen, &map, InputKind::Mouse);
    let region = |id| {
        out.hits
            .iter()
            .find(|region| region.id == id)
            .map(|region| match region.shape {
                crate::hit::HitShape::Rect(rect) => RectF::from(rect),
                _ => RectF::default(),
            })
            .expect("a hit region")
    };
    let rect_42 = region(cell_id(42));
    assert_eq!(screen.pointer_move(rect_42.center()), MapInput::Used);
    assert_eq!(screen.focus(), Some(42));
    // No hit region on a cell without a zone, and no selection move.
    assert!(!out.hits.iter().any(|region| region.id == cell_id(0)));
    let empty = PointF::new(rect_42.x - rect_42.width, rect_42.y);
    assert_eq!(screen.pointer_move(empty), MapInput::Unused);
    assert_eq!(screen.click(cell_id(42)), MapInput::Used);
    assert!(screen.details());
    // While the details show, a move does not change the selection.
    assert_eq!(
        screen.pointer_move(region(cell_id(22)).center()),
        MapInput::Unused
    );
    assert_eq!(screen.click(cell_id(42)), MapInput::Used);
    assert!(!screen.details());
    screen.click(cell_id(22));
    assert_eq!(screen.focus(), Some(22));
    assert!(screen.details());
    assert_eq!(screen.click(ids::SCREEN), MapInput::Used);
    assert!(!screen.details());
    assert_eq!(screen.click(ids::SCREEN), MapInput::Unused);
    assert_eq!(screen.click(ids::CLOSE), MapInput::Close);
}

#[test]
fn the_places_have_names_and_the_selected_place_is_the_focus() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    let out = build(&mut screen, &map);
    assert!(out.node.modal);
    assert_eq!(out.node.name.as_deref(), Some("World map"));
    let chart = find(&out.node, ids::CHART).expect("the list of places");
    let names: Vec<_> = chart
        .children
        .iter()
        .map(|node| node.name.clone().unwrap_or_default())
        .collect();
    assert_eq!(
        names,
        [
            "Start town, row 3, column 3, you are here",
            "Something to do, row 3, column 4, needs an item",
            "Not visited yet, row 3, column 6",
            "Visited place, row 5, column 3",
            "Visited place, row 7, column 7",
        ]
    );
    assert_eq!(chart.children[0].selected, Some(true));
    assert_eq!(chart.children[1].selected, Some(false));
    assert_eq!(
        screen.a11y_action(&A11yAction::Focus(cell_id(66))),
        MapInput::Used
    );
    let out = build(&mut screen, &map);
    assert_eq!(out.focus, Some(cell_id(66)));
    assert_eq!(
        screen.a11y_action(&A11yAction::Focus(cell_id(0))),
        MapInput::Unused
    );
    assert_eq!(
        screen.a11y_action(&A11yAction::Activate(cell_id(66))),
        MapInput::Used
    );
    assert!(screen.details());
    let key = find(&out.node, ids::KEY).expect("the map key");
    assert_eq!(key.children.len(), 14);
    assert_eq!(key.children[0].name.as_deref(), Some("Visited place"));
    let prompts = find(&out.node, ids::PROMPTS).expect("the prompts");
    let prompt_names: Vec<_> = prompts
        .children
        .iter()
        .map(|node| node.name.clone().unwrap_or_default())
        .collect();
    assert_eq!(
        prompt_names,
        [
            "W, A, S, D: Select a place",
            "E: View details",
            "Q: Close the map"
        ]
    );
}

#[test]
fn the_debug_switch_asks_for_the_real_pictures_of_all_zones() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    let layout = layout();
    let prompts = MapPrompts::default();
    let asked = std::cell::Cell::new(0);
    let view = MapView {
        layout: &layout,
        painter: &FakePainter,
        map: &map,
        input: InputKind::Touch,
        prompts: &prompts,
        miniatures: true,
        terrain: &|_| {
            asked.set(asked.get() + 1);
            Some(Terrain::Water)
        },
        item_name: &|_| String::new(),
    };
    let out = screen.build(&view);
    assert_eq!(out.miniatures, vec![10, 11, 12, 13, 14]);
    let images = out
        .part
        .items
        .iter()
        .filter(|item| {
            matches!(item, DrawItem::Image(image) if matches!(image.texture, crate::TextureId::Picture { .. }))
        })
        .count();
    assert_eq!(images, 5);
    // The terrain of each zone is asked one time, also after a reset.
    let _ = screen.build(&view);
    screen.reset();
    let _ = screen.build(&view);
    assert_eq!(asked.get(), 5);
}

#[test]
fn touch_hides_the_selection_ring_until_the_details_show() {
    let map = fake_map();
    let mut screen = MapScreen::new();
    let rings = |out: &MapOut| {
        out.part
            .items
            .iter()
            .filter(|item| {
                matches!(item, DrawItem::Stroke { stroke, .. } if stroke.paint == Paint::Solid(crate::theme::ink::INK) && (stroke.width - 2.5).abs() < 0.01)
            })
            .count()
    };
    let out = build_with(&mut screen, &map, InputKind::Touch);
    assert_eq!(rings(&out), 0);
    screen.click(cell_id(22));
    let out = build_with(&mut screen, &map, InputKind::Touch);
    assert_eq!(rings(&out), 1);
}
