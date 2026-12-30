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
        name: (speaker == Speaker::Hero).then(|| "Indy".to_owned()),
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
    focus_look: Option<crate::focus_look::FocusLook>,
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
            focus_look: None,
        }
    }

    fn build(&self, screen: &mut JournalScreen) -> JournalOut {
        self.build_with(screen, &FakePainter)
    }

    fn build_with(&self, screen: &mut JournalScreen, painter: &dyn HudPainter) -> JournalOut {
        let view = JournalView {
            layout: &self.layout,
            painter,
            input: self.input,
            prompts: &self.prompts,
            lines: &self.lines,
            requests: &[],
            map: None,
            has_map: false,
            terrain: &|_| None,
            item_name: &|_| String::new(),
            teleports: &[],
            mention_named: &|_| None,
            written_names: &[],
            face: &|speaker| speaker_tile(speaker, Some(93)),
            focus_look: self.focus_look,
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
    let book = Frame::new(&compute_layout(Viewport::new(1440.0, 900.0, 1.0)));
    assert_eq!(book.form, Form::Book);
    assert!((book.scale - (828.0_f32 / 836.0).min(1440.0 / 1408.0)).abs() < 1e-4);
    let phone = Frame::new(&compute_layout(Viewport::new(390.0, 844.0, 3.0)));
    assert_eq!(phone.form, Form::Page);
    assert!((phone.scale - 1.0).abs() < f32::EPSILON);
    assert!((phone.width - 390.0).abs() < f32::EPSILON);
    let wide_portrait = Frame::new(&compute_layout(Viewport::new(820.0, 1180.0, 1.0)));
    assert_eq!(wide_portrait.form, Form::Page);
    assert!(wide_portrait.scale > 1.0);
    assert!(wide_portrait.width <= 640.0);
    // A phone in landscape: the two pages at the size of the window, with the sizes of the
    // page form (journal review 2).
    let landscape = Frame::new(&compute_layout(Viewport::new(844.0, 390.0, 3.0)));
    assert_eq!(landscape.form, Form::Book);
    assert!(landscape.short);
    assert_eq!(landscape.content_form(), Form::Page);
    assert!((landscape.scale - 1.0).abs() < f32::EPSILON);
    assert!((landscape.width - 844.0).abs() < f32::EPSILON);
    assert_eq!(landscape.pages().len(), 2);
    assert!(!book.short);
    assert!(!phone.short);
}

use super::book::Frame;

/// A state that differs from another only in what the last build gave (the People page
/// count, the focus order) builds the same, and [`JournalScreen::after_kept_build`] gives the
/// state that its own build leaves: the warm-up builds of one serve the other.
#[test]
fn the_page_count_and_the_focus_order_do_not_change_a_build() {
    let fixture = Fixture::new(1440.0, 900.0, many_talks(20));
    let mut screen = JournalScreen::new();
    fixture.build(&mut screen);
    assert!(screen.page_count() > 3, "the People pages are counted");
    for section in [Section::People, Section::Hints, Section::Map] {
        let _ = screen.set_section(section);
        fixture.build(&mut screen);
        let mut other = screen.clone();
        other.page_count = 0;
        other.focus_order.clear();
        assert_ne!(other, screen);
        assert!(other.builds_as(&screen), "{section:?}");
        let (mut built, mut other_built) = (screen.clone(), other.clone());
        let (out, other_out) = (fixture.build(&mut built), fixture.build(&mut other_built));
        assert_eq!(out.part, other_out.part, "{section:?}");
        assert_eq!(out.node, other_out.node, "{section:?}");
        assert_eq!(other.after_kept_build(&built), other_built, "{section:?}");
    }
    let mut other = screen.clone();
    other.page += 2;
    assert!(!other.builds_as(&screen), "the page counts");
}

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

/// A click on a tab gives it the focus but shows no ring, as `:focus-visible` in a browser;
/// the next key shows the ring again (journal review 2).
#[test]
fn a_click_on_a_tab_shows_no_focus_ring() {
    let fixture = Fixture::new(1440.0, 900.0, many_talks(3));
    let table = BindingTable::default();
    let mut screen = JournalScreen::new();
    let rings = |out: &JournalOut| {
        out.part
            .items
            .iter()
            .filter(|item| {
                matches!(item, DrawItem::Stroke { stroke, .. }
                    if stroke.paint == crate::Paint::Solid(crate::theme::gold::GOLD))
            })
            .count()
    };
    fixture.build(&mut screen);
    screen.click(tab_id(Section::Hints));
    assert_eq!(screen.focus(), Some(tab_id(Section::Hints)));
    assert_eq!(
        rings(&fixture.build(&mut screen)),
        0,
        "no ring after a click"
    );
    screen.key(&ScreenKey::down(KeyCode::Digit3), &table);
    assert_eq!(
        rings(&fixture.build(&mut screen)),
        1,
        "a key shows the ring"
    );
}

/// The user (2026-12-22): a lifted tab takes its fastener (the clip of People) with it.
#[test]
fn a_lifted_tab_holds_its_fastener() {
    let mut fixture = Fixture::new(1920.0, 1080.0, many_talks(3));
    fixture.focus_look = Some(crate::focus_look::FocusLook {
        pull: (0.0, 0.0),
        rise: 1.0,
    });
    let table = BindingTable::default();
    let mut screen = JournalScreen::new();
    fixture.build(&mut screen);
    screen.remote_pad_down(
        Control::Gamepad(GamepadButton::DPadUp),
        &table,
        Duration::ZERO,
    );
    assert_eq!(screen.focus(), Some(tab_id(Section::People)));
    let out = fixture.build(&mut screen);
    let lifts: Vec<&crate::Lift> = out
        .part
        .items
        .iter()
        .filter_map(|item| match item {
            DrawItem::Lift(lift) => Some(lift),
            _ => None,
        })
        .collect();
    assert_eq!(lifts.len(), 1, "one lifted tab");
    let frame = Frame::new(&fixture.layout);
    let mut clip = Vec::new();
    let tab = book::side_tab(frame.shown_book(), 0);
    book::fastener(&mut clip, &frame, Section::People, true, tab);
    assert_ne!(clip.len(), 0, "People has a clip");
    assert!(
        lifts[0].items.ends_with(&clip),
        "the clip is in the lifted tab"
    );
    let outside = out.part.items.iter().filter(|item| clip.contains(item));
    assert_eq!(outside.count(), 0, "the clip is not under the lift too");
}

/// The side tabs start below the top edge of the pages, on the TV too, where the short book
/// shares its height between them (the user, 2026-12-24).
#[test]
fn the_side_tabs_start_below_the_top_edge_of_the_pages() {
    let viewports = [
        Viewport::new(1920.0, 1080.0, 1.0).with_tv(true),
        Viewport::new(1920.0, 1080.0, 1.0),
        Viewport::new(1440.0, 900.0, 1.0),
        Viewport::new(1280.0, 720.0, 1.0),
    ];
    for viewport in viewports {
        let frame = Frame::new(&compute_layout(viewport));
        if frame.form != Form::Book {
            continue;
        }
        let page_top = frame.pages()[0].y;
        let first = book::side_tab(frame.shown_book(), 0);
        assert!(
            first.y >= page_top,
            "{}x{} tv {}: tab at {}, page at {page_top}",
            viewport.width,
            viewport.height,
            viewport.tv,
            first.y
        );
        let last = book::side_tab(frame.shown_book(), 2);
        let shown = frame.shown_book();
        assert!(
            last.y + last.height <= shown.y + shown.height,
            "the last tab is in the book"
        );
    }
}

/// The user (2026-12-22): on a TV the text of the journal reads from a sofa.
#[test]
fn on_a_tv_the_journal_is_a_short_book_with_larger_text() {
    let desk = Frame::new(&compute_layout(Viewport::new(1920.0, 1080.0, 1.0)));
    let tv = Frame::new(&compute_layout(
        Viewport::new(1920.0, 1080.0, 1.0).with_tv(true),
    ));
    assert!(tv.short && tv.form == Form::Book);
    assert_eq!(tv.content_form(), Form::Page);
    assert!(
        tv.scale >= desk.scale * 1.5,
        "{} on a TV, {} on a desk",
        tv.scale,
        desk.scale
    );
}

/// The user (2026-12-22): on tvOS the title and "Paused" grow with the Back button, as the
/// dialogs do.
#[test]
fn the_top_bar_grows_on_a_tv() {
    let size_of = |tv: bool, words: &str| {
        let mut fixture = Fixture::new(1920.0, 1080.0, many_talks(3));
        fixture.layout = compute_layout(Viewport::new(1920.0, 1080.0, 1.0).with_tv(tv));
        let mut out = fixture.build(&mut JournalScreen::new());
        let chrome = out.take_chrome();
        chrome
            .items
            .iter()
            .chain(&out.part.items)
            .find_map(|item| match item {
                DrawItem::Text(line) => line
                    .spans
                    .iter()
                    .find(|span| span.text.to_lowercase() == words.to_lowercase())
                    .map(|span| span.style.size_px),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no {words:?}"))
    };
    for words in [da_i18n::text("journal-title"), da_i18n::text("hud-paused")] {
        let (desk, tv) = (size_of(false, words), size_of(true, words));
        assert!(tv > desk * 1.5, "{words}: {desk} on a desk, {tv} on a TV");
    }
}

/// The capitals of "Paused" are in the middle of its pill (the user, 2026-12-22).
#[test]
fn the_paused_label_is_centered_on_its_capitals() {
    for tv in [false, true] {
        let mut fixture = Fixture::new(1920.0, 1080.0, many_talks(3));
        fixture.layout = compute_layout(Viewport::new(1920.0, 1080.0, 1.0).with_tv(tv));
        let mut out = fixture.build(&mut JournalScreen::new());
        let chrome = out.take_chrome();
        let items: Vec<&DrawItem> = chrome.items.iter().chain(&out.part.items).collect();
        let paused = da_i18n::text("hud-paused").to_lowercase();
        let at = items
            .iter()
            .position(|item| {
                matches!(item, DrawItem::Text(line)
                    if line.spans.iter().any(|span| span.text.to_lowercase() == paused))
            })
            .expect("the Paused label");
        let DrawItem::Text(line) = items[at] else {
            unreachable!()
        };
        let size = line.spans[0].style.size_px;
        let caps = line.origin.y
            + size * (crate::hud::draw::LINE_HEIGHT_EM / 2.0 - crate::theme::CAPS_DROP_EM);
        let pill = items[..at]
            .iter()
            .rev()
            .find_map(|item| match item {
                DrawItem::Fill {
                    shape: crate::Shape::RoundRect { rect, .. },
                    ..
                } => Some(*rect),
                _ => None,
            })
            .expect("the pill");
        let middle = pill.y + pill.height / 2.0;
        assert!(
            (caps - middle).abs() < 0.5,
            "tv {tv}: capitals at {caps}, pill middle at {middle}"
        );
    }
}

/// J2 in People: a swipe moves the focus over the page buttons that turn a page, and only
/// the press turns the page (the user, 2026-12-22).
#[test]
fn a_remote_moves_over_the_page_buttons_and_the_press_turns_the_page() {
    let fixture = Fixture::new(1920.0, 1080.0, many_talks(40));
    let table = BindingTable::default();
    let mut screen = JournalScreen::new();
    let press = |screen: &mut JournalScreen, button| {
        screen.remote_pad_down(Control::Gamepad(button), &table, Duration::ZERO)
    };
    fixture.build(&mut screen);
    assert_eq!(screen.form(), Form::Book);
    assert!(screen.page_count() > 5, "{} pages", screen.page_count());
    assert_eq!(screen.page_buttons(), [ids::OLDER], "Newer turns no page");
    press(&mut screen, GamepadButton::DPadRight);
    assert_eq!(screen.focus(), Some(ids::OLDER));
    press(&mut screen, GamepadButton::DPadRight);
    assert_eq!(screen.focus(), Some(ids::OLDER));
    assert_eq!(screen.page(), 0, "a swipe turns no page");
    press(&mut screen, GamepadButton::South);
    assert_eq!(screen.page(), 2);
    fixture.build(&mut screen);
    press(&mut screen, GamepadButton::DPadLeft);
    assert_eq!(screen.focus(), Some(ids::NEWER));
    press(&mut screen, GamepadButton::South);
    assert_eq!(screen.page(), 0);
    assert_eq!(
        screen.focus(),
        Some(ids::OLDER),
        "Newer turns no page now: the focus goes to Older"
    );
    fixture.build(&mut screen);
    press(&mut screen, GamepadButton::DPadLeft);
    assert!(
        screen.on_tabs(),
        "left from the left button goes to the tabs"
    );
    press(&mut screen, GamepadButton::DPadRight);
    press(&mut screen, GamepadButton::DPadDown);
    assert_eq!(screen.focus(), Some(ids::OLDER));
    press(&mut screen, GamepadButton::DPadUp);
    assert!(screen.on_tabs(), "up goes to the tabs");
}

/// A move of the focus between the page buttons draws only the focus mark again, with and
/// without the focus look.
#[test]
fn a_move_between_page_buttons_changes_only_the_focus_mark() {
    for look in [
        None,
        Some(crate::focus_look::FocusLook {
            pull: (0.0, 0.0),
            rise: 1.0,
        }),
    ] {
        let mut fixture = Fixture::new(1920.0, 1080.0, many_talks(40));
        fixture.focus_look = look;
        let table = BindingTable::default();
        let mut screen = JournalScreen::new();
        let press = |screen: &mut JournalScreen, button| {
            screen.remote_pad_down(Control::Gamepad(button), &table, Duration::ZERO)
        };
        fixture.build(&mut screen);
        press(&mut screen, GamepadButton::DPadRight);
        press(&mut screen, GamepadButton::South);
        let older = fixture.build(&mut screen);
        press(&mut screen, GamepadButton::DPadLeft);
        let newer = fixture.build(&mut screen);
        assert_eq!(screen.focus(), Some(ids::NEWER));
        assert!(!older.focus_mark.is_empty(), "a focus mark");
        assert_ne!(older.focus_mark, newer.focus_mark);
        assert_eq!(older.part.items, newer.part.items, "look {look:?}");
        let lifted = newer
            .focus_mark
            .iter()
            .any(|item| matches!(item, DrawItem::Lift(_)));
        assert_eq!(lifted, look.is_some());
    }
}

/// J2: on a Siri Remote, up from the top of a page moves the focus to the tabs; up and down
/// choose a tab there, and right goes to the page.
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
    press(&mut screen, GamepadButton::DPadRight);
    assert!(!screen.on_tabs(), "right goes to the page");
    press(&mut screen, GamepadButton::DPadLeft);
    assert!(screen.on_tabs(), "left goes back to the tabs");
    press(&mut screen, GamepadButton::DPadDown);
    assert_eq!(screen.section(), Section::Map);
    assert_eq!(
        fixture.build(&mut screen).focus,
        Some(tab_id(Section::Map)),
        "one focus: the tab, not a place of the map"
    );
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

/// On tvOS the focus always shows (the user, 2026-12-30): from the tab of People it goes to
/// the first page button, and it stays on the tab when no button turns a page. The same on the
/// Map section before the hero has the map.
#[test]
fn a_remote_leaves_the_tabs_only_for_something_that_takes_the_focus() {
    let table = BindingTable::default();
    for (talks, focus) in [
        (many_talks(40), ids::OLDER),
        (many_talks(1), tab_id(Section::People)),
    ] {
        let fixture = Fixture::new(1920.0, 1080.0, talks);
        for button in [GamepadButton::DPadRight, GamepadButton::South] {
            let mut screen = JournalScreen::new();
            screen.focus_open_tab();
            assert_eq!(
                fixture.build(&mut screen).focus,
                Some(tab_id(Section::People))
            );
            screen.remote_pad_down(Control::Gamepad(button), &table, Duration::ZERO);
            assert_eq!(fixture.build(&mut screen).focus, Some(focus), "{button:?}");
        }
    }
    let fixture = Fixture::new(1920.0, 1080.0, many_talks(1));
    let mut screen = JournalScreen::new();
    screen.preview_section(Section::Map);
    fixture.build(&mut screen);
    screen.remote_pad_down(
        Control::Gamepad(GamepadButton::DPadRight),
        &table,
        Duration::ZERO,
    );
    assert!(screen.on_tabs(), "no map: the focus stays on the tab");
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
    assert_eq!(out.tiles, vec![93]);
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
        let kinds: Vec<_> = deco.kinds().collect();
        for (index, kind) in kinds.iter().enumerate() {
            assert!(!kinds[index + 1..].contains(kind), "each kind once");
        }
    }
    let mut fixture = Fixture::new(1440.0, 900.0, many_talks(3));
    let mut screen = JournalScreen::new();
    screen.set_seed(7);
    let first = fixture.build(&mut screen).part.items;
    fixture.lines = many_talks(2);
    fixture.build(&mut screen);
    fixture.lines = many_talks(3);
    assert_eq!(
        screen.seed(),
        7,
        "only the world seed decides the decorations"
    );
    assert_eq!(fixture.build(&mut screen).part.items, first);
}

/// The user (2026-12-30): only its fastener lies on the open tab of a phone, no decoration.
#[test]
fn no_ticket_lies_on_the_open_tab_of_a_phone() {
    let fixtures = [320.0, 390.0].map(|width| Fixture::new(width, 780.0, many_talks(3)));
    let mut tickets = 0;
    for seed in 0..200 {
        for (fixture, section) in fixtures
            .iter()
            .flat_map(|each| Section::ALL.map(|s| (each, s)))
        {
            let mut screen = JournalScreen::new();
            screen.set_seed(seed);
            screen.set_section(section);
            let out = fixture.build(&mut screen);
            let tab = find(&out.node, tab_id(section)).unwrap();
            let tab = tab.bounds.unwrap();
            #[expect(clippy::cast_precision_loss, reason = "screen coordinates")]
            let (left, right, bottom) = (
                tab.x as f32,
                (tab.x + tab.width.cast_signed()) as f32,
                (tab.y + tab.height.cast_signed()) as f32 + 20.0,
            );
            let mut layers = Vec::new();
            for item in &out.part.items {
                match item {
                    DrawItem::PushLayer(layer) => layers.push(layer.transform),
                    DrawItem::PopLayer => {
                        layers.pop();
                    }
                    DrawItem::Text(line) if line.spans.iter().any(|s| s.text.contains('º')) => {
                        let at = layers
                            .iter()
                            .rev()
                            .find_map(|each| *each)
                            .map_or(line.origin, |transform| transform.center);
                        tickets += 1;
                        assert!(
                            at.x < left || at.x > right || at.y > bottom,
                            "seed {seed}: a ticket at {at:?} on {tab:?}"
                        );
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(tickets > 50, "the seeds show tickets: {tickets}");
}

/// Each page (a section and its first page that shows) has its own decorations; the first
/// People page keeps the seed of the game (journal review 2).
#[test]
fn each_page_has_its_own_decorations() {
    let seed = 7;
    assert_eq!(book::page_seed(seed, Section::People, 0), seed);
    let mut seeds = vec![seed];
    for section in Section::ALL {
        for page in 0..4 {
            let each = book::page_seed(seed, section, page);
            assert_eq!(
                each,
                book::page_seed(seed, section, page),
                "the same each time"
            );
            seeds.push(each);
        }
    }
    seeds.sort_unstable();
    seeds.dedup();
    assert_eq!(seeds.len(), 1 + Section::ALL.len() * 4 - 1, "all different");
    let decorations: Vec<_> = seeds.iter().map(|&s| book::pick_decorations(s)).collect();
    assert!(
        decorations.windows(2).any(|pair| pair[0] != pair[1]),
        "the pages do not all look the same"
    );
}

/// The widths of [`FakePainter`], but 0 for the label of a ticket, and no real widths
/// (as the text warm-up of `Ui::prepare_step`).
struct CollectingPainter;

impl TextMeasure for CollectingPainter {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        if text.contains('º') {
            0.0
        } else {
            FakePainter.width(text, style)
        }
    }

    fn real_widths(&self) -> bool {
        false
    }
}

impl HudPainter for CollectingPainter {
    fn symbol_size(&self, symbol: &Symbol, scale: f32) -> (f32, f32) {
        FakePainter.symbol_size(symbol, scale)
    }

    fn symbol(&self, symbol: &Symbol, rect: RectF, scale: f32) -> Vec<DrawItem> {
        FakePainter.symbol(symbol, rect, scale)
    }
}

/// The decorations of a build with no real widths are not kept ([`decor::Kept`]): the
/// next build draws the ticket with its real width.
#[test]
fn decorations_from_no_real_widths_are_not_kept() {
    let seed = (0..1000)
        .find(|&seed| {
            book::pick_decorations(seed)
                .kinds()
                .any(|kind| kind == decor::Kind::Ticket)
        })
        .expect("a seed with a ticket");
    let fixture = Fixture::new(1440.0, 900.0, many_talks(3));
    let mut fresh = JournalScreen::new();
    fresh.set_seed(seed);
    let expected = fixture.build(&mut fresh).part.items;
    let mut screen = JournalScreen::new();
    screen.set_seed(seed);
    let collected = fixture
        .build_with(&mut screen, &CollectingPainter)
        .part
        .items;
    assert_ne!(collected, expected, "the ticket width counts");
    assert_eq!(fixture.build(&mut screen).part.items, expected);
}

/// A page keeps the decorations that it got when it showed first.
#[test]
fn a_page_keeps_its_decorations() {
    let fixture = Fixture::new(1440.0, 900.0, many_talks(3));
    let mut screen = JournalScreen::new();
    screen.set_seed(7);
    let first = fixture.build(&mut screen).part.items;
    screen.set_section(Section::Hints);
    let hints = fixture.build(&mut screen).part.items;
    screen.set_section(Section::People);
    assert_eq!(fixture.build(&mut screen).part.items, first);
    let mut fresh = JournalScreen::new();
    fresh.set_seed(7);
    fresh.set_section(Section::Hints);
    assert_eq!(
        fixture.build(&mut fresh).part.items,
        hints,
        "the seed, the section and the page decide them, not the way to the page"
    );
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
    for family in [PadFamily::SiriRemote, PadFamily::SiriRemoteTouch] {
        let remote = journal_prompts(InputKind::Gamepad, &table, family, KeyStyle::Names);
        assert!(
            matches!(
                remote.close,
                Some(PromptSymbol::Pad(crate::input::symbols::PadGlyph::Remote {
                    part: crate::input::symbols::RemotePart::Back,
                    ..
                }))
            ),
            "Back shows the Back or MENU button of the remote: {:?}",
            remote.close
        );
    }
}

/// The number of decorations of a page.
fn decoration_count(deco: book::Decorations) -> usize {
    deco.count()
}

/// The golden seed: the most decorations, with a liquid mark and an edge item.
fn is_full(deco: book::Decorations) -> bool {
    decoration_count(deco) == book::MAX_DECORATIONS
        && deco.kinds().any(super::decor::Kind::is_liquid)
        && deco.kinds().any(|kind| !kind.is_liquid())
}

/// A page (left and right together) has from 0 to 4 decorations, and each count shows up
/// (journal review 2).
#[test]
fn a_page_has_at_most_four_decorations() {
    let mut counts = [0; book::MAX_DECORATIONS + 1];
    for seed in 0..2000 {
        let count = decoration_count(book::pick_decorations(seed));
        assert!(count <= book::MAX_DECORATIONS, "seed {seed}: {count}");
        counts[count] += 1;
    }
    assert!(counts.iter().all(|&each| each > 0), "{counts:?}");
}

/// The seed of the golden pictures in `da-ui-rendering/tests/journal.rs` shows the most
/// decorations, with each sort of them.
#[test]
fn the_golden_seed_shows_all_decorations() {
    assert!(is_full(book::pick_decorations(GOLDEN_SEED)));
}

/// Search help: the first seeds with the most decorations.
#[test]
#[ignore = "a search tool, not a test"]
fn print_full_seeds() {
    for seed in 0..2000 {
        let deco = book::pick_decorations(seed);
        if is_full(deco) {
            println!("seed {seed}: {deco:?}");
        }
    }
}

const GOLDEN_SEED: u32 = 48;
