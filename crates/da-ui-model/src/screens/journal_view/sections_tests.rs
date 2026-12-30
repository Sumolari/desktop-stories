//! Model tests of the Hints section and the Map sheet, through the journal screen: the
//! request lists of both forms, the scroll, the place rows, the selection, the details
//! bubble with its ids, "Read in People" and "No map yet", with a fake text measure and a
//! small fake world map.

use da_engine::generator::Point;
use da_frontend::{
    BindingTable, CellMark, JournalEntry, JournalRequest, KeyStyle, MapCell, MapOverview, Speaker,
    Terrain,
};
use da_input::KeyCode;

use super::super::map_sheet::{cell_id, sheet_ids};
use super::super::{
    JournalInput, JournalOut, JournalPrompts, JournalScreen, JournalView, Section, journal_prompts,
    speaker_tile,
};
use super::{card_id, hint_ids};
use crate::a11y::{A11yNode, A11yRole};
use crate::hud::{HudPainter, Symbol};
use crate::input::WheelUnit;
use crate::input::detect::InputKind;
use crate::input::gamepad_ids::PadFamily;
use crate::layout::{Layout, Viewport, compute_layout};
use crate::screens::ScreenKey;
use crate::{DrawItem, RectF, TextMeasure, TextStyle, WidgetId};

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

/// Zones at 22 (hero, town), 23 (puzzle with a person) and 42 (plain).
fn fake_map() -> MapOverview {
    let mut cells: Vec<MapCell> = (0..100)
        .map(|_| MapCell {
            zone: None,
            visited: false,
            mark: None,
            ..zone_cell(0)
        })
        .collect();
    cells[22] = MapCell {
        mark: Some(CellMark::Town),
        ..zone_cell(10)
    };
    cells[23] = MapCell {
        mark: Some(CellMark::Puzzle { solved: false }),
        text: Some("necesita una pieza...".to_owned()),
        needed_item: Some(441),
        people: vec![812],
        ..zone_cell(11)
    };
    cells[42] = zone_cell(13);
    MapOverview {
        cells,
        hero: Point { x: 2, y: 2 },
        has_map: true,
    }
}

fn line(sequence: u32, talk: u32, cell: usize, speaker: Speaker, text: &str) -> JournalEntry {
    JournalEntry {
        sequence,
        talk,
        zone: 11,
        map_cell: Some(cell),
        speaker,
        name: Some(format!("Person {sequence}")),
        text: text.to_owned(),
        request: true,
        item: None,
    }
}

/// `count` requests of different people in cell 23; the request `index` is done when
/// `done(index)`.
fn requests(count: u32, done: impl Fn(u32) -> bool) -> (Vec<JournalEntry>, Vec<JournalRequest>) {
    let mut lines = Vec::new();
    let mut list = Vec::new();
    for talk in 0..count {
        lines.push(line(
            talk,
            talk,
            23,
            Speaker::Tile(800 + u16::try_from(talk).unwrap()),
            "Hace poco robaron un AMULETO de unas excavaciones cercanas. Tráemelo y te \
             dejaré pasar.",
        ));
        list.push(JournalRequest {
            cell: 23,
            entry: usize::try_from(talk).unwrap(),
            done: done(talk),
        });
    }
    (lines, list)
}

struct Fixture {
    layout: Layout,
    prompts: JournalPrompts,
    input: InputKind,
    lines: Vec<JournalEntry>,
    requests: Vec<JournalRequest>,
    map: Option<MapOverview>,
    teleports: Vec<usize>,
}

impl Fixture {
    fn new(width: f64, height: f64, dpr: f64) -> Self {
        let input = InputKind::Keyboard;
        Self {
            layout: compute_layout(Viewport::new(width, height, dpr)),
            prompts: journal_prompts(
                input,
                &BindingTable::default(),
                PadFamily::Xbox,
                KeyStyle::Names,
            ),
            input,
            lines: Vec::new(),
            requests: Vec::new(),
            map: None,
            teleports: Vec::new(),
        }
    }

    fn book() -> Self {
        Self::new(1440.0, 900.0, 1.0)
    }

    fn phone() -> Self {
        Self::new(390.0, 844.0, 3.0)
    }

    fn build(&self, screen: &mut JournalScreen) -> JournalOut {
        screen.build(&JournalView {
            layout: &self.layout,
            painter: &FakePainter,
            input: self.input,
            prompts: &self.prompts,
            lines: &self.lines,
            requests: &self.requests,
            map: self.map.as_ref(),
            has_map: self.map.is_some(),
            terrain: &|zone| {
                Some(if zone % 2 == 0 {
                    Terrain::Forest
                } else {
                    Terrain::Sand
                })
            },
            item_name: &|tile| format!("Item {tile}"),
            teleports: &self.teleports,
            mention_named: &|_| None,
            written_names: &[],
            face: &|speaker| speaker_tile(speaker, Some(93)),
            focus_look: None,
        })
    }

    /// A screen on `section`, built once.
    fn open(&self, section: Section) -> (JournalScreen, JournalOut) {
        let mut screen = JournalScreen::default();
        screen.reset();
        screen.set_section(section);
        let out = self.build(&mut screen);
        (screen, out)
    }
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

#[test]
fn the_book_shows_open_requests_left_and_done_requests_right() {
    let mut fixture = Fixture::book();
    (fixture.lines, fixture.requests) = requests(3, |index| index == 1);
    let (_, out) = fixture.open(Section::Hints);
    let open_head = find(&out.node, WidgetId(hint_ids::HEAD)).unwrap();
    assert_eq!(open_head.name.as_deref(), Some("Open requests, 2 to do"));
    let done_head = find(&out.node, WidgetId(hint_ids::HEAD + 1)).unwrap();
    assert_eq!(done_head.name.as_deref(), Some("Done, 1 done"));
    let first = find(&out.node, card_id(0).unwrap()).unwrap();
    assert_eq!(first.role, A11yRole::ListItem);
    assert!(
        first
            .name
            .as_deref()
            .unwrap()
            .starts_with("Person 0: Hace poco")
    );
    let done = find(&out.node, card_id(2).unwrap()).unwrap();
    assert!(done.name.as_deref().unwrap().contains("Done."));
    assert!(
        done.description
            .as_deref()
            .unwrap()
            .starts_with("No map yet")
    );
    assert!(out.hits.iter().any(|hit| Some(hit.id) == card_id(0)));
    assert!(out.tiles.contains(&800));
}

#[test]
fn an_empty_page_form_shows_the_empty_text() {
    let fixture = Fixture::phone();
    let (_, out) = fixture.open(Section::Hints);
    let empty = find(&out.node, WidgetId(hint_ids::EMPTY)).unwrap();
    assert_eq!(
        empty.name.as_deref(),
        Some("When someone asks you for something, the request goes here.")
    );
    let head = find(&out.node, WidgetId(hint_ids::HEAD)).unwrap();
    assert_eq!(head.name.as_deref(), Some("Requests, 0 open · 0 done"));
}

#[test]
fn many_requests_scroll_with_the_wheel() {
    let mut fixture = Fixture::phone();
    (fixture.lines, fixture.requests) = requests(12, |_| false);
    let (mut screen, out) = fixture.open(Section::Hints);
    let list = find(&out.node, WidgetId(hint_ids::LIST)).unwrap();
    assert!(list.scrollable);
    let page = list.bounds.unwrap();
    #[expect(clippy::cast_precision_loss, reason = "screen coordinates")]
    let point = crate::PointF::new(page.x as f32 + 10.0, page.y as f32 + 10.0);
    assert_eq!(
        screen.wheel(point, 3.0, WheelUnit::Lines),
        JournalInput::Used
    );
    assert!(screen.hints.offset(0) > 0.0);
    fixture.build(&mut screen);
    assert_eq!(
        screen.wheel(point, -1000.0, WheelUnit::Pixels),
        JournalInput::Used
    );
    assert!(screen.hints.offset(0).abs() < f32::EPSILON);
}

/// The user (2026-12-22): with a Siri Remote the list follows the thumb, as the game text:
/// a swipe up shows the requests below; left goes to the tabs.
#[test]
fn a_remote_swipe_drags_the_requests() {
    use da_input::{Control, GamepadButton};
    let mut fixture = Fixture::phone();
    (fixture.lines, fixture.requests) = requests(12, |_| false);
    let (mut screen, _) = fixture.open(Section::Hints);
    let table = BindingTable::default();
    let swipe = |screen: &mut JournalScreen, button| {
        screen.remote_pad_down(Control::Gamepad(button), &table, std::time::Duration::ZERO);
        fixture.build(screen);
    };
    swipe(&mut screen, GamepadButton::DPadUp);
    let down = screen.hints.offset(0);
    assert!(down > 0.0, "a swipe up shows the lines below");
    swipe(&mut screen, GamepadButton::DPadDown);
    assert!(screen.hints.offset(0) < down);
    assert!(!screen.on_tabs());
    swipe(&mut screen, GamepadButton::DPadLeft);
    assert!(screen.on_tabs());
}

#[test]
fn the_map_sheet_shows_no_map_yet_before_the_map() {
    let fixture = Fixture::book();
    let (_, out) = fixture.open(Section::Map);
    assert!(find(&out.node, sheet_ids::NO_MAP).is_some());
    assert!(find(&out.node, sheet_ids::CHART).is_none());
}

#[test]
fn a_click_on_a_place_opens_its_bubble_with_journal_ids() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    (fixture.lines, fixture.requests) = requests(1, |_| false);
    let (mut screen, out) = fixture.open(Section::Map);
    let chart = find(&out.node, sheet_ids::CHART).unwrap();
    assert_eq!(chart.children.len(), 3);
    assert_eq!(screen.click(cell_id(23)), JournalInput::Used);
    let out = fixture.build(&mut screen);
    let bubble = WidgetId(super::ids::MAP_FIRST + 5);
    assert!(find(&out.node, bubble).is_some());
    assert!(out.hits.iter().all(|hit| !(8000..9000).contains(&hit.id.0)));
    assert!(out.tiles.contains(&800), "the face of the person");
    // A second click on the same place closes the bubble.
    screen.click(cell_id(23));
    let out = fixture.build(&mut screen);
    assert!(find(&out.node, bubble).is_none());
}

#[test]
fn read_in_people_opens_the_people_section() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    (fixture.lines, fixture.requests) = requests(1, |_| false);
    let (mut screen, _) = fixture.open(Section::Map);
    screen.click(cell_id(23));
    fixture.build(&mut screen);
    let read = WidgetId(super::ids::MAP_FIRST + 6);
    screen.click(read);
    assert_eq!(screen.section(), Section::People);
}

#[test]
fn arrows_move_the_selection_and_esc_closes_the_details_first() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    let (mut screen, _) = fixture.open(Section::Map);
    assert_eq!(screen.map.selected(), Some(22));
    let table = BindingTable::default();
    assert_eq!(
        screen.key(&ScreenKey::down(KeyCode::ArrowRight), &table),
        JournalInput::Used
    );
    assert_eq!(screen.map.selected(), Some(23));
    screen.key(&ScreenKey::down(KeyCode::Enter), &table);
    assert!(screen.map.details_open());
    screen.key(&ScreenKey::down(KeyCode::Escape), &table);
    assert!(!screen.map.details_open());
}

/// A move of the selection changes only the focus mark over the section: the GPU keeps the
/// picture of the section (the Apple TV HD took 40 to 60 ms to draw it again). The open
/// details bubble goes over the ring, so the ring is then in the section.
#[test]
fn a_move_of_the_selection_changes_only_the_focus_mark() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    let (mut screen, _) = fixture.open(Section::Map);
    let table = BindingTable::default();
    let before = fixture.build(&mut screen);
    screen.key(&ScreenKey::down(KeyCode::ArrowRight), &table);
    let after = fixture.build(&mut screen);
    assert!(!before.focus_mark.is_empty(), "a focus mark");
    assert_ne!(before.focus_mark, after.focus_mark);
    assert_eq!(before.part.items, after.part.items);
    screen.key(&ScreenKey::down(KeyCode::Enter), &table);
    let details = fixture.build(&mut screen);
    assert!(
        details.focus_mark.is_empty(),
        "the ring is under the bubble"
    );
}

/// The details bubble is on a level over the decorations, and the decorations keep clear of
/// both texts of the details prompt (the user, 2026-12-24): no bubble finds new places for
/// the decorations, and the bubble draws over the edge items.
#[test]
fn the_details_bubble_draws_over_the_decorations_and_keeps_their_places() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    let (mut screen, _) = fixture.open(Section::Map);
    let table = BindingTable::default();
    let details = |screen: &mut JournalScreen| {
        screen.key(&ScreenKey::down(KeyCode::Enter), &table);
        let out = fixture.build(screen);
        assert!(screen.map.details_open());
        out
    };
    fixture.build(&mut screen);
    let (spreads, edge) = screen.kept_decor.0.borrow().last();
    assert!(!edge.is_empty(), "edge items on the spread");
    let first = details(&mut screen);
    assert_eq!(
        screen.kept_decor.0.borrow().last(),
        (spreads, edge.clone()),
        "the decorations of the closed details"
    );
    screen.key(&ScreenKey::down(KeyCode::ArrowRight), &table);
    fixture.build(&mut screen);
    let second = details(&mut screen);
    assert_ne!(first.part.items, second.part.items, "another bubble");
    assert_eq!(
        screen.kept_decor.0.borrow().last(),
        (spreads, edge.clone()),
        "the decorations of the first bubble"
    );
    let items = &second.part.items;
    let at = items
        .windows(edge.len())
        .position(|run| run == edge.as_slice())
        .expect("the edge items in the journal");
    assert!(
        find(&second.node, sheet_ids::BUBBLE).is_some() && items.len() > at + edge.len(),
        "the bubble draws after the edge items"
    );
}

/// The prompt row has room for both texts of the details prompt as if they were drawn at
/// once (the user, 2026-12-24): at each width, also those where only one text wraps, the
/// open of the details moves neither the chart nor the row.
#[test]
fn the_details_prompt_takes_the_room_of_both_its_texts() {
    let table = BindingTable::default();
    for width in (360..=1440).step_by(2) {
        let mut fixture = Fixture::new(f64::from(width), 900.0, 1.0);
        fixture.map = Some(fake_map());
        let (mut screen, closed) = fixture.open(Section::Map);
        screen.key(&ScreenKey::down(KeyCode::Enter), &table);
        let open = fixture.build(&mut screen);
        assert!(screen.map.details_open(), "details at width {width}");
        for id in [sheet_ids::CHART, sheet_ids::PROMPTS] {
            let bounds = |out: &JournalOut| find(&out.node, id).and_then(|node| node.bounds);
            assert_eq!(bounds(&closed), bounds(&open), "{id:?} at width {width}");
        }
    }
}

/// A move of the focus between the cards of Hints draws only the focus mark again.
#[test]
fn a_move_between_cards_changes_only_the_focus_mark() {
    let mut fixture = Fixture::book();
    (fixture.lines, fixture.requests) = requests(3, |_| false);
    let (mut screen, _) = fixture.open(Section::Hints);
    let table = BindingTable::default();
    let tab_to = |screen: &mut JournalScreen, index| {
        for _ in 0..20 {
            if screen.focus() == card_id(index) {
                return fixture.build(screen);
            }
            screen.key(&ScreenKey::down(KeyCode::Tab), &table);
            fixture.build(screen);
        }
        panic!("Tab gives no focus to card {index}");
    };
    let first = tab_to(&mut screen, 0);
    let second = tab_to(&mut screen, 1);
    assert_eq!(first.focus, card_id(0));
    assert_eq!(second.focus, card_id(1));
    assert!(!first.focus_mark.is_empty(), "a focus mark");
    assert_ne!(first.focus_mark, second.focus_mark);
    assert_eq!(first.part.items, second.part.items);
}

#[test]
fn the_bubble_shows_each_person_with_the_last_line_of_that_person() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    let person = Speaker::Tile(800);
    fixture.lines = vec![
        line(0, 0, 23, person, "The first words."),
        line(1, 1, 42, Speaker::Tile(801), "Words in another place."),
        line(2, 2, 23, person, "The last words."),
    ];
    let (mut screen, _) = fixture.open(Section::Map);
    screen.click(cell_id(23));
    let out = fixture.build(&mut screen);
    let bubble = find(&out.node, sheet_ids::BUBBLE).expect("the bubble");
    assert_eq!(bubble.name.as_deref(), Some("Necesita"));
    assert_eq!(
        find(bubble, sheet_ids::BUBBLE_TEXT).and_then(|node| node.name.as_deref()),
        Some("Item 441")
    );
    assert_eq!(
        find(bubble, sheet_ids::BUBBLE_PEOPLE).and_then(|node| node.name.as_deref()),
        Some("Person 2: \u{201C}The last words.\u{201D}")
    );
    assert!(find(bubble, sheet_ids::READ).is_some());
    assert!(out.tiles.contains(&441) && out.tiles.contains(&800));
}

#[test]
fn a_place_with_no_talks_has_no_people_and_no_read_in_people() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    let (mut screen, _) = fixture.open(Section::Map);
    screen.click(cell_id(22));
    let out = fixture.build(&mut screen);
    let bubble = find(&out.node, sheet_ids::BUBBLE).expect("the bubble");
    assert_eq!(bubble.name.as_deref(), Some("Start town"));
    assert!(find(bubble, sheet_ids::BUBBLE_HERE).is_some());
    assert!(find(bubble, sheet_ids::BUBBLE_PEOPLE).is_none());
    assert!(find(bubble, sheet_ids::READ).is_none());
    assert_eq!(screen.click(sheet_ids::READ), JournalInput::Unused);
}

/// A46 and A53: in the Map section, Tab goes over the frame, then the buttons of the open
/// bubble; it does not close the journal.
#[test]
fn tab_goes_over_the_frame_then_the_bubble() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    (fixture.lines, fixture.requests) = requests(1, |_| false);
    let (mut screen, _) = fixture.open(Section::Map);
    screen.click(cell_id(23));
    fixture.build(&mut screen);
    let order = screen.focus_order.clone();
    let read = order
        .iter()
        .position(|&id| id == WidgetId(super::ids::MAP_FIRST + 6))
        .expect("Read in People");
    assert_eq!(order[0], super::ids::CLOSE);
    assert!(
        order[..read]
            .iter()
            .all(|&id| crate::screens::journal_view::is_frame_id(id) || id.0 >= sheet_ids::CELL)
    );
    let table = BindingTable::default();
    for _ in 0..order.len() {
        assert_eq!(
            screen.key(&ScreenKey::down(KeyCode::Tab), &table),
            JournalInput::Used
        );
    }
    assert_eq!(screen.focus(), order.last().copied());
}

/// A56: on a phone the map sheet keeps the size of the JS sheet (`mapSheet(278)`: cells of
/// 27 px). On a narrower phone the page padding gets smaller first (it was 24 px cells at
/// 360 px and 20 px cells at 320 px).
#[test]
fn the_phone_map_sheet_keeps_its_js_size() {
    for (width, cell_px) in [(390.0, 27), (360.0, 26), (320.0, 22)] {
        let mut fixture = Fixture::new(width, 844.0, 3.0);
        fixture.map = Some(fake_map());
        let (_, out) = fixture.open(Section::Map);
        let cell = find(&out.node, cell_id(22))
            .and_then(|node| node.bounds)
            .unwrap();
        assert_eq!(cell.width, cell_px * 3, "at {width} px");
    }
}

/// The user (2026-12-30): on a phone the map stays in its place and only its key scrolls.
#[test]
fn only_the_key_of_the_phone_map_scrolls() {
    let mut fixture = Fixture::new(320.0, 640.0, 2.0);
    fixture.map = Some(fake_map());
    let (mut screen, out) = fixture.open(Section::Map);
    let chart = |out: &JournalOut| find(&out.node, sheet_ids::CHART).unwrap().bounds.unwrap();
    let place = chart(&out);
    #[expect(clippy::cast_precision_loss, reason = "screen coordinates")]
    let below = |y: f32| crate::PointF::new(place.x as f32 + 40.0, place.y as f32 + y);
    #[expect(clippy::cast_precision_loss, reason = "screen coordinates")]
    let height = place.height as f32;
    let on_map = below(height / 2.0);
    assert_eq!(
        screen.wheel(on_map, 40.0, WheelUnit::Pixels),
        JournalInput::Unused
    );
    let on_key = below(height + 300.0);
    assert_eq!(
        screen.wheel(on_key, 40.0, WheelUnit::Pixels),
        JournalInput::Used
    );
    let scrolled = fixture.build(&mut screen);
    assert_eq!(chart(&scrolled), place);
    assert_ne!(scrolled.part.items, out.part.items);
}

/// W34: during a teleport choice, the bubble of a teleport target has "Teleport here" in
/// place of "Read in People", and the button asks for the teleport.
#[test]
fn the_bubble_of_a_teleport_target_teleports() {
    let mut fixture = Fixture::book();
    fixture.map = Some(fake_map());
    fixture.lines = vec![line(0, 0, 23, Speaker::Tile(800), "Words.")];
    fixture.teleports = vec![23];
    let (mut screen, _) = fixture.open(Section::Map);
    screen.click(cell_id(23));
    let out = fixture.build(&mut screen);
    let bubble = find(&out.node, sheet_ids::BUBBLE).expect("the bubble");
    assert_eq!(
        find(bubble, sheet_ids::READ).and_then(|node| node.name.as_deref()),
        Some("Teleport here")
    );
    assert_eq!(
        screen.click(sheet_ids::READ),
        JournalInput::Teleport { cell: 23 }
    );
}
