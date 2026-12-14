//! Model tests of the journal screen: the forms, the People pages and their turns, the
//! sections (tabs, digits, LT / RT), "Read in People", closing, the seeded decorations,
//! the face tiles and the accessibility names, with a fake text measure.

use da_frontend::{BindingTable, JournalEntry, KeyStyle, Speaker};
use da_input::{Control, GamepadButton, KeyCode};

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

fn line(sequence: u32, talk: u32, zone: u16, speaker: Speaker, text: &str) -> JournalEntry {
    JournalEntry {
        sequence,
        talk,
        zone,
        map_cell: Some(usize::from(zone)),
        speaker,
        name: None,
        text: text.to_owned(),
        request: false,
        item: None,
    }
}

/// `count` talks of different people, each in its own zone (zone = talk + 1), with two
/// long lines each; the oldest talk is with the hero.
fn many_talks(count: u32) -> Vec<JournalEntry> {
    let long = "Hace poco robaron un AMULETO de unas excavaciones cercanas. Tráemelo y te \
                dejaré pasar, que no tengo todo el día para esperar a un gringo como tú.";
    let mut lines = Vec::new();
    for talk in 0..count {
        let speaker = if talk == 0 {
            Speaker::Hero
        } else {
            Speaker::Character(u16::try_from(talk).unwrap())
        };
        let zone = u16::try_from(talk).unwrap() + 1;
        lines.push(line(talk * 2, talk, zone, speaker, long));
        lines.push(line(talk * 2 + 1, talk, zone, speaker, long));
    }
    lines
}

struct Fixture {
    layout: crate::layout::Layout,
    prompts: JournalPrompts,
    lines: Vec<JournalEntry>,
    input: InputKind,
}

impl Fixture {
    fn new(width: f64, height: f64, lines: Vec<JournalEntry>) -> Self {
        let table = BindingTable::default();
        Self {
            layout: compute_layout(Viewport::new(width, height, 1.0)),
            prompts: journal_prompts(
                InputKind::Keyboard,
                &table,
                PadFamily::Xbox,
                KeyStyle::Names,
            ),
            lines,
            input: InputKind::Keyboard,
        }
    }

    fn build(&self, screen: &mut JournalScreen) -> JournalOut {
        let view = JournalView {
            layout: &self.layout,
            painter: &FakePainter,
            input: self.input,
            prompts: &self.prompts,
            lines: &self.lines,
            requests: &[],
            map: None,
            has_map: false,
            miniatures: false,
            terrain: &|_| None,
            item_name: &|_| String::new(),
            teleports: &[],
            mention_named: &|_| None,
            face: &speaker_tile,
        };
        screen.build(&view)
    }
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

#[test]
fn the_form_follows_the_window() {
    let book = Frame::new(
        &compute_layout(Viewport::new(1440.0, 900.0, 1.0)),
        InputKind::Mouse,
    );
    assert_eq!(book.form, Form::Book);
    assert!((book.scale - (828.0_f32 / 836.0).min(1440.0 / 1408.0)).abs() < 1e-4);
    let phone = Frame::new(
        &compute_layout(Viewport::new(390.0, 844.0, 3.0)),
        InputKind::Touch,
    );
    assert_eq!(phone.form, Form::Page);
    assert!((phone.scale - 1.0).abs() < f32::EPSILON);
    assert!((phone.width - 390.0).abs() < f32::EPSILON);
    let wide_portrait = Frame::new(
        &compute_layout(Viewport::new(820.0, 1180.0, 1.0)),
        InputKind::Mouse,
    );
    assert_eq!(wide_portrait.form, Form::Page);
    assert!(wide_portrait.scale > 1.0);
    assert!(wide_portrait.width <= 640.0);
}

use super::book::Frame;

#[test]
fn the_book_turns_two_pages_and_the_page_form_one() {
    let fixture = Fixture::new(1440.0, 900.0, many_talks(20));
    let mut screen = JournalScreen::new();
    let out = fixture.build(&mut screen);
    let count = screen.page_count();
    assert!(count > 3, "20 talks fill more than 3 pages, got {count}");
    assert_eq!(screen.page(), 0);
    let caption = find(&out.node, ids::CAPTION).expect("the live page numbers");
    assert_eq!(caption.live, Some(A11yLive::Polite));
    assert_eq!(
        caption.name.as_deref(),
        Some(&*format!("Pages 1–2 of {count}"))
    );
    let newer = find(&out.node, ids::NEWER).expect("Newer");
    assert!(newer.disabled);

    let table = BindingTable::default();
    assert_eq!(
        screen.key(&ScreenKey::down(KeyCode::KeyD), &table),
        JournalInput::Used
    );
    fixture.build(&mut screen);
    assert_eq!(screen.page(), 2);
    assert_eq!(screen.click(ids::NEWER), JournalInput::Used);
    fixture.build(&mut screen);
    assert_eq!(screen.page(), 0);
    assert_eq!(screen.turn_page(-1), JournalInput::Used);
    assert_eq!(screen.page(), 0);

    let phone = Fixture::new(390.0, 844.0, many_talks(20));
    let mut screen = JournalScreen::new();
    phone.build(&mut screen);
    assert_eq!(screen.form(), Form::Page);
    screen.pad_down(
        Control::Gamepad(GamepadButton::RightShoulder),
        &table,
        Duration::ZERO,
    );
    phone.build(&mut screen);
    assert_eq!(screen.page(), 1);
}

#[test]
fn a_new_line_shows_the_newest_page_again() {
    let mut fixture = Fixture::new(1440.0, 900.0, many_talks(20));
    let mut screen = JournalScreen::new();
    fixture.build(&mut screen);
    screen.turn_page(1);
    fixture.build(&mut screen);
    assert_eq!(screen.page(), 2);
    fixture.lines = many_talks(21);
    fixture.build(&mut screen);
    assert_eq!(screen.page(), 0);
}

#[test]
fn sections_change_with_tabs_digits_and_triggers() {
    let fixture = Fixture::new(1440.0, 900.0, many_talks(3));
    let table = BindingTable::default();
    let mut screen = JournalScreen::new();
    assert_eq!(screen.section(), Section::People);
    screen.key(&ScreenKey::down(KeyCode::Digit2), &table);
    assert_eq!(screen.section(), Section::Hints);
    screen.click(tab_id(Section::Map));
    assert_eq!(screen.section(), Section::Map);
    screen.pad_down(
        Control::Gamepad(GamepadButton::RightTrigger),
        &table,
        Duration::ZERO,
    );
    assert_eq!(screen.section(), Section::People, "RT goes round");
    screen.pad_down(
        Control::Gamepad(GamepadButton::LeftTrigger),
        &table,
        Duration::ZERO,
    );
    assert_eq!(screen.section(), Section::Map, "LT goes round");
    let out = fixture.build(&mut screen);
    let tabs = find(&out.node, ids::TABS).expect("the tab list");
    assert_eq!(tabs.role, A11yRole::TabList);
    let names: Vec<_> = tabs
        .children
        .iter()
        .map(|tab| tab.name.clone().unwrap())
        .collect();
    assert_eq!(names, ["People", "Hints", "Map"]);
    let selected: Vec<_> = tabs.children.iter().map(|tab| tab.selected).collect();
    assert_eq!(selected, [Some(false), Some(false), Some(true)]);
    assert!(tabs.children.iter().all(|tab| tab.role == A11yRole::Tab));
    assert!(
        out.hits
            .iter()
            .any(|region| region.id == tab_id(Section::People))
    );
    let panel = find(&out.node, ids::PANEL).expect("the panel");
    assert_eq!(panel.name.as_deref(), Some("Map"));
    // A page turn does nothing out of People.
    assert_eq!(screen.turn_page(1), JournalInput::Unused);
}

/// J2: on a Siri Remote, up from the top of a page moves the focus to the tabs; up and down
/// choose a tab there, and right goes back to the page.
#[test]
fn a_remote_moves_the_focus_to_the_tabs_and_back() {
    let fixture = Fixture::new(1920.0, 1080.0, many_talks(3));
    let table = BindingTable::default();
    let mut screen = JournalScreen::new();
    let press = |screen: &mut JournalScreen, button| {
        screen.remote_pad_down(Control::Gamepad(button), &table, Duration::ZERO)
    };
    fixture.build(&mut screen);
    assert!(!screen.on_tabs());
    assert_eq!(
        press(&mut screen, GamepadButton::DPadUp),
        JournalInput::Used
    );
    assert!(screen.on_tabs());
    let out = fixture.build(&mut screen);
    assert_eq!(
        out.focus,
        Some(tab_id(Section::People)),
        "the tab shows the focus"
    );
    press(&mut screen, GamepadButton::DPadDown);
    assert_eq!(screen.section(), Section::Hints);
    assert_eq!(screen.focus(), Some(tab_id(Section::Hints)));
    press(&mut screen, GamepadButton::DPadDown);
    assert_eq!(screen.section(), Section::Map);
    press(&mut screen, GamepadButton::DPadRight);
    assert!(!screen.on_tabs(), "right goes back to the page");
    press(&mut screen, GamepadButton::DPadUp);
    press(&mut screen, GamepadButton::DPadUp);
    assert_eq!(
        screen.section(),
        Section::Hints,
        "up on the tabs chooses the tab above"
    );
    assert_eq!(
        press(&mut screen, GamepadButton::East),
        JournalInput::Close,
        "Back on the tabs closes the journal"
    );
}

#[test]
fn read_in_people_opens_the_page_of_the_zone() {
    let fixture = Fixture::new(1440.0, 900.0, many_talks(20));
    let mut screen = JournalScreen::new();
    screen.set_section(Section::Map);
    // Zone 1 is the oldest talk: the last page.
    screen.open_at(1);
    fixture.build(&mut screen);
    assert_eq!(screen.section(), Section::People);
    let last = screen.page_count() - 1;
    assert_eq!(screen.page(), last - last % 2);
    // The request is used one time only.
    fixture.build(&mut screen);
    assert_eq!(screen.page(), last - last % 2);
}

#[test]
fn close_comes_from_esc_the_close_key_b_and_the_button() {
    let table = BindingTable::default();
    let mut screen = JournalScreen::new();
    assert_eq!(
        screen.key(&ScreenKey::down(KeyCode::Escape), &table),
        JournalInput::Close
    );
    assert_eq!(
        screen.key(&ScreenKey::down(KeyCode::KeyQ), &table),
        JournalInput::Close
    );
    assert_eq!(
        screen.pad_down(
            Control::Gamepad(GamepadButton::East),
            &table,
            Duration::ZERO
        ),
        JournalInput::Close
    );
    assert_eq!(screen.click(ids::CLOSE), JournalInput::Close);
    assert_eq!(
        screen.key(&ScreenKey::down(KeyCode::KeyX), &table),
        JournalInput::Unused
    );
}

#[test]
fn people_entries_are_readable_and_faces_are_tiles() {
    let fixture = Fixture::new(1440.0, 900.0, many_talks(2));
    let mut screen = JournalScreen::new();
    let out = fixture.build(&mut screen);
    assert_eq!(out.tiles, vec![HERO_TILE]);
    let left = find(&out.node, page_id(0)).expect("the left page");
    assert_eq!(left.role, A11yRole::Group);
    assert_eq!(left.name.as_deref(), Some("Left page"));
    let entries: Vec<_> = left
        .children
        .iter()
        .filter(|node| node.role == A11yRole::Group)
        .collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name.as_deref(), Some("Someone"));
    assert_eq!(entries[1].name.as_deref(), Some("Indy"));
    let texts: Vec<_> = entries[0]
        .children
        .iter()
        .filter(|node| node.role == A11yRole::Label)
        .collect();
    assert_eq!(texts.len(), 2);
    assert!(texts[0].name.as_deref().unwrap().contains("AMULETO"));
    let image = entries[0]
        .children
        .iter()
        .find(|node| node.role == A11yRole::Image)
        .expect("the mini map");
    assert!(image.name.as_deref().unwrap().starts_with("No map yet"));
    assert_eq!(find(&out.node, ids::SCREEN).unwrap().role, A11yRole::Dialog);
}

#[test]
fn an_empty_journal_says_no_talks_yet() {
    let fixture = Fixture::new(390.0, 844.0, Vec::new());
    let mut screen = JournalScreen::new();
    let out = fixture.build(&mut screen);
    assert_eq!(screen.page_count(), 0);
    let page = find(&out.node, page_id(0)).expect("the page");
    assert!(
        page.children
            .iter()
            .any(|node| node.name.as_deref() == Some("No talks yet"))
    );
    assert_eq!(out.tiles, Vec::<u16>::new());
}

#[test]
fn decorations_come_from_the_seed() {
    let one = book::pick_decorations(7);
    assert_eq!(one, book::pick_decorations(7));
    let seeds: Vec<_> = (0..20).map(book::pick_decorations).collect();
    assert!(seeds.iter().any(|deco| *deco != one));
    for deco in &seeds {
        if let Some(coffee) = deco.coffee {
            assert!((70.0..270.0).contains(&coffee.bottom));
            assert!((-30.0..30.0).contains(&coffee.rotation));
        }
        for page in [deco.left, deco.right] {
            assert!(page.outer.is_none_or(|at| (0.2..0.8).contains(&at)));
            assert!(page.top.is_none_or(|(at, _)| (0.15..0.75).contains(&at)));
        }
    }
    let mut fixture = Fixture::new(1440.0, 900.0, many_talks(3));
    let mut screen = JournalScreen::new();
    screen.set_seed(7);
    fixture.build(&mut screen);
    fixture.lines = many_talks(2);
    fixture.build(&mut screen);
    assert_ne!(screen.seed(), 7, "a shorter journal is a new game");
}

#[test]
fn prompts_follow_the_input() {
    let table = BindingTable::default();
    let keys = journal_prompts(
        InputKind::Keyboard,
        &table,
        PadFamily::Xbox,
        KeyStyle::Names,
    );
    assert!(keys.tab_digits);
    assert!(keys.newer.is_some() && keys.older.is_some() && keys.close.is_some());
    let pad = journal_prompts(InputKind::Gamepad, &table, PadFamily::Xbox, KeyStyle::Names);
    assert!(!pad.tab_digits);
    assert!(pad.previous_section.is_some() && pad.next_section.is_some());
    let mouse = journal_prompts(InputKind::Mouse, &table, PadFamily::Xbox, KeyStyle::Names);
    assert!(mouse.close.is_none() && mouse.newer.is_none());
}

/// The seed of the golden pictures in `da-ui-rendering/tests/journal.rs` shows all the
/// decorations.
#[test]
fn the_golden_seed_shows_all_decorations() {
    let deco = book::pick_decorations(GOLDEN_SEED);
    assert!(deco.coffee.is_some() && deco.ticket && deco.note && deco.thread);
    assert!(deco.left.top.is_some() || deco.right.top.is_some());
    assert!(deco.left.outer.is_some() || deco.right.outer.is_some());
}

/// Search help: the first seeds with all the decorations.
#[test]
#[ignore = "a search tool, not a test"]
fn print_full_seeds() {
    for seed in 0..200 {
        let deco = book::pick_decorations(seed);
        if deco.coffee.is_some()
            && deco.ticket
            && deco.note
            && deco.thread
            && (deco.left.top.is_some() || deco.right.top.is_some())
            && (deco.left.outer.is_some() || deco.right.outer.is_some())
        {
            println!("seed {seed}: {deco:?}");
        }
    }
}

const GOLDEN_SEED: u32 = 14;
