//! Model tests of Help: navigation buttons, scroll limits, link focus order, popup notes,
//! pictures and accessibility names, with a small fake help file.

use std::collections::BTreeMap;

use da_formats::help::{Help as HelpFile, Picture, Span, Topic};
use da_frontend::KeyModifiers;

use super::*;
use crate::dialogs::DialogPlacement;
use crate::hud::{HudPainter, Symbol};
use crate::layout::{Layout, Viewport, compute_layout};
use crate::{DrawItem, Image, RectF, TextMeasure, TextStyle};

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

fn text(words: &str) -> Span {
    Span::Text(words.to_owned())
}

fn link(words: &str, topic: usize, popup: bool) -> Span {
    Span::Link {
        text: words.to_owned(),
        topic: Some(topic),
        popup,
    }
}

/// Contents with two links; a long topic with a picture and a popup link; a short note.
pub fn sample_help() -> HelpFile {
    let long: Vec<Vec<Span>> = (0..40)
        .map(|index| {
            vec![text(&format!(
                "Line {index} of a long topic about the map."
            ))]
        })
        .collect();
    let mut map_topic = vec![
        vec![
            Span::Picture(7),
            Span::Tab,
            text("Lucasio - the base. See the "),
            link("note", 2, true),
            text("."),
        ],
        vec![text("Back to the "), link("contents", 0, false), text(".")],
    ];
    map_topic.extend(long);
    let mut pictures = BTreeMap::new();
    pictures.insert(
        7,
        Picture {
            width: 2,
            height: 2,
            pixels: vec![[1, 2, 3]; 4],
        },
    );
    HelpFile {
        title: "Help".to_owned(),
        topics: vec![
            Topic {
                title: "Help Contents".to_owned(),
                paragraphs: vec![
                    vec![text("Contents")],
                    vec![link("THE STORY", 1, false)],
                    vec![link("THE MAP", 1, false)],
                    vec![Span::Link {
                        text: "NO TOPIC".to_owned(),
                        topic: None,
                        popup: false,
                    }],
                ],
            },
            Topic {
                title: "The map".to_owned(),
                paragraphs: map_topic,
            },
            Topic {
                title: "A note".to_owned(),
                paragraphs: vec![vec![text("The note text.")]],
            },
        ],
        pictures,
    }
}

fn layout() -> Layout {
    compute_layout(Viewport::new(1440.0, 900.0, 1.0))
}

fn build(
    screen: &mut HelpScreen,
    help: Option<&HelpFile>,
    nav: &HelpNavigation,
    note: Option<usize>,
) -> PageOut {
    let layout = layout();
    let ctx = SheetCtx {
        layout: &layout,
        painter: &FakePainter,
        placement: DialogPlacement::Popup,
        focus: None,
        hover: None,
        continue_prompt: None,
        back_prompt: None,
        second_prompt: None,
        focus_look: None,
        hologram: false,
    };
    screen.build(&HelpView {
        sheet: &ctx,
        help,
        navigation: nav,
        note,
    })
}

fn key(code: KeyCode) -> ScreenKey {
    ScreenKey::down(code)
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

fn all(node: &A11yNode, out: &mut Vec<A11yNode>) {
    out.push(node.clone());
    for child in &node.children {
        all(child, out);
    }
}

#[test]
fn the_contents_links_come_after_the_buttons_in_the_focus_order() {
    let help = sample_help();
    let nav = HelpNavigation::new(help.topics.len());
    let mut screen = HelpScreen::new();
    let out = build(&mut screen, Some(&help), &nav, None);
    let first = WidgetId(ids::LINK_FIRST);
    let second = WidgetId(ids::LINK_FIRST + 1);
    // Back, Contents and ◀ are off on the contents topic.
    assert_eq!(screen.focus_order(), [ids::CLOSE, ids::NEXT, first, second]);
    assert!(out.hits.iter().any(|hit| hit.id == first));
    // The link with no topic is plain text.
    assert!(find(&out.node, WidgetId(ids::LINK_FIRST + 2)).is_none());
    let node = find(&out.node, first).expect("a link node");
    assert_eq!(node.role, A11yRole::Link);
    assert_eq!(node.name.as_deref(), Some("THE STORY"));
    assert!(node.bounds.is_some());
}

#[test]
fn tab_moves_the_focus_and_enter_follows_the_link() {
    let help = sample_help();
    let nav = HelpNavigation::new(help.topics.len());
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    assert_eq!(screen.key(&key(KeyCode::Enter)), PageInput::Unused);
    for _ in 0..4 {
        assert_eq!(screen.key(&key(KeyCode::Tab)), PageInput::Used);
    }
    assert_eq!(screen.focus(), Some(WidgetId(ids::LINK_FIRST + 1)));
    assert_eq!(
        screen.key(&key(KeyCode::Enter)),
        PageInput::Press(DialogButton::HelpLink {
            topic: 1,
            popup: false
        })
    );
    let back_tab = ScreenKey {
        modifiers: KeyModifiers {
            ctrl: false,
            shift: true,
        },
        ..key(KeyCode::Tab)
    };
    screen.key(&back_tab);
    screen.key(&back_tab);
    assert_eq!(screen.focus(), Some(ids::NEXT));
    assert_eq!(
        screen.key(&key(KeyCode::Space)),
        PageInput::Press(DialogButton::HelpNext)
    );
    // Keys of the navigation go to the dialogs.
    assert_eq!(screen.key(&key(KeyCode::ArrowLeft)), PageInput::Unused);
    assert_eq!(screen.key(&key(KeyCode::Escape)), PageInput::Unused);
}

#[test]
fn the_scroll_stays_in_its_limits_and_goes_to_the_top_on_a_new_topic() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    let max = screen.page_scroll().max();
    assert!(max > 0.0);
    screen.key(&key(KeyCode::ArrowUp));
    assert!(screen.page_scroll().offset().abs() < f32::EPSILON);
    screen.key(&key(KeyCode::ArrowDown));
    assert!((screen.page_scroll().offset() - LINE_STEP).abs() < 0.01);
    for _ in 0..100 {
        screen.key(&key(KeyCode::PageDown));
    }
    assert!((screen.page_scroll().offset() - max).abs() < 0.01);
    let paper = screen.paper;
    screen.wheel(paper.center(), -3.0, WheelUnit::Lines);
    assert!((screen.page_scroll().offset() - (max - 3.0 * LINE_STEP)).abs() < 0.01);
    nav.go(0);
    build(&mut screen, Some(&help), &nav, None);
    assert!(screen.page_scroll().offset().abs() < f32::EPSILON);
}

#[test]
fn a_focused_link_out_of_the_view_scrolls_into_it() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    for _ in 0..100 {
        screen.key(&key(KeyCode::PageDown));
    }
    let contents = WidgetId(ids::LINK_FIRST + 1);
    assert_eq!(
        screen.a11y_action(&A11yAction::Focus(contents)),
        PageInput::Used
    );
    let out = build(&mut screen, Some(&help), &nav, None);
    assert!(out.hits.iter().any(|hit| hit.id == contents));
    assert_eq!(
        screen.click(contents),
        PageInput::Press(DialogButton::HelpLink {
            topic: 0,
            popup: false
        })
    );
}

#[test]
fn the_pad_goes_from_link_to_link_and_scrolls_after_the_last() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    screen.pad(FocusDirection::Down);
    assert_eq!(screen.focus(), Some(WidgetId(ids::LINK_FIRST)));
    screen.pad(FocusDirection::Down);
    assert_eq!(screen.focus(), Some(WidgetId(ids::LINK_FIRST + 1)));
    screen.pad(FocusDirection::Down);
    assert!(screen.page_scroll().offset() > 0.0);
    assert_eq!(
        screen.activate_focus(),
        PageInput::Press(DialogButton::HelpLink {
            topic: 0,
            popup: false
        })
    );
}

/// A move of the focus between the links of the page changes only the focus part: the
/// page part stays the same, so the GPU keeps its picture (on the Apple TV HD each move
/// drew all the page again).
#[test]
fn a_focus_move_between_links_changes_only_the_focus_part() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    let none = build(&mut screen, Some(&help), &nav, None);
    assert!(none.focus_mark.is_none());
    screen.pad(FocusDirection::Down);
    let first = build(&mut screen, Some(&help), &nav, None);
    screen.pad(FocusDirection::Down);
    let second = build(&mut screen, Some(&help), &nav, None);
    assert_eq!(screen.focus(), Some(WidgetId(ids::LINK_FIRST + 1)));
    assert_eq!(first.part, none.part);
    assert_eq!(second.part, none.part);
    let (first, second) = (first.focus_mark.unwrap(), second.focus_mark.unwrap());
    assert_eq!(first.id, FOCUS_PART);
    assert_ne!(first.items, second.items);
    assert!(
        second
            .items
            .iter()
            .any(|item| matches!(item, DrawItem::Stroke { .. })),
        "the ring is in the focus part"
    );
}

/// With a note open, the ring of a page link stays in the page part, under the note.
#[test]
fn with_a_note_the_ring_of_a_page_link_stays_under_the_note() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    screen.pad(FocusDirection::Down);
    assert_eq!(screen.focus(), Some(WidgetId(ids::LINK_FIRST)));
    let out = build(&mut screen, Some(&help), &nav, Some(0));
    assert!(out.focus_mark.is_none());
}

/// The user (2026-12-22): a swipe left or right on the page goes to the Previous or Next
/// button; only a press changes the topic.
#[test]
fn left_and_right_on_the_page_go_to_the_previous_and_next_buttons() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    screen.pad(FocusDirection::Down);
    assert_eq!(screen.pad(FocusDirection::Right), PageInput::Used);
    assert_eq!(screen.focus(), Some(ids::NEXT));
    screen.pad(FocusDirection::Down);
    assert_eq!(screen.pad(FocusDirection::Left), PageInput::Used);
    assert_eq!(screen.focus(), Some(ids::PREVIOUS));
    assert_eq!(
        screen.activate_focus(),
        PageInput::Press(DialogButton::HelpPrevious)
    );
}

/// The user (2026-12-22): the pad reaches the buttons over the page, up from its top.
#[test]
fn up_from_the_top_of_the_page_goes_to_the_buttons() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    assert_eq!(screen.pad(FocusDirection::Up), PageInput::Used);
    let first = screen.focus().expect("a button has the focus");
    assert!(
        [ids::BACK, ids::CONTENTS].contains(&first),
        "the first button that works: {first:?}"
    );
    screen.pad(FocusDirection::Right);
    let second = screen.focus().unwrap();
    assert_ne!(second, first, "right goes to the next button");
    assert_eq!(
        screen.activate_focus(),
        PageInput::Press(match second {
            ids::CONTENTS => DialogButton::HelpContents,
            _ => DialogButton::HelpPrevious,
        })
    );
    screen.pad(FocusDirection::Left);
    assert_eq!(screen.focus(), Some(first));
    assert!(screen.on_buttons());
    screen.pad(FocusDirection::Down);
    assert_eq!(
        screen.focus(),
        Some(WidgetId(ids::LINK_FIRST)),
        "down goes to the first link of the page under the buttons"
    );
    assert!(!screen.on_buttons());
}

#[test]
fn a_popup_note_shows_over_the_page_with_its_close_button() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    build(&mut screen, Some(&help), &nav, None);
    screen.key(&key(KeyCode::Tab));
    let out = build(&mut screen, Some(&help), &nav, Some(2));
    // A focus that was on a control goes to the close button of the note.
    assert_eq!(screen.focus(), Some(ids::NOTE_CLOSE));
    assert_eq!(screen.focus_order().last(), Some(&ids::NOTE_CLOSE));
    let note = find(&out.node, ids::NOTE).expect("the note node");
    assert_eq!(note.name.as_deref(), Some("A note"));
    let close = out
        .hits
        .iter()
        .find(|hit| hit.id == ids::NOTE_CLOSE)
        .expect("the close hit");
    assert!(close.z > out.hits.iter().find(|h| h.id == ids::NOTE).expect("note").z);
    assert_eq!(
        screen.activate_focus(),
        PageInput::Press(DialogButton::CloseHelpNote)
    );
    build(&mut screen, Some(&help), &nav, None);
    assert_eq!(screen.focus(), None);
}

#[test]
fn pictures_are_images_of_their_texture() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    let out = build(&mut screen, Some(&help), &nav, None);
    assert_eq!(out.pictures, [7]);
    assert!(out.part.items.iter().any(|item| matches!(
        item,
        DrawItem::Image(Image { texture, .. }) if *texture == picture_texture(7)
    )));
    let (width, height, rgba) = picture_rgba(&help, 7).expect("the picture");
    assert_eq!((width, height), (2, 2));
    assert_eq!(&rgba[..4], [1, 2, 3, 255]);
}

#[test]
fn every_node_that_acts_has_a_name_and_the_title_is_live() {
    let help = sample_help();
    let mut nav = HelpNavigation::new(help.topics.len());
    nav.go(1);
    let mut screen = HelpScreen::new();
    let out = build(&mut screen, Some(&help), &nav, Some(2));
    let mut nodes = Vec::new();
    all(&out.node, &mut nodes);
    for node in &nodes {
        if node.clickable || node.focusable {
            assert!(node.name.is_some(), "{node:?}");
        }
    }
    let previous = find(&out.node, ids::PREVIOUS).expect("previous");
    assert_eq!(previous.name.as_deref(), Some("Previous topic"));
    let title = find(&out.node, ids::TITLE).expect("title");
    assert_eq!(title.name.as_deref(), Some("The map"));
    assert_eq!(title.live, Some(A11yLive::Polite));
}

#[test]
fn with_no_help_file_the_page_says_so_and_the_buttons_are_off() {
    let nav = HelpNavigation::new(0);
    let mut screen = HelpScreen::new();
    let out = build(&mut screen, None, &nav, None);
    assert_eq!(screen.focus_order(), [ids::CLOSE]);
    let title = find(&out.node, ids::TITLE).expect("title");
    assert_eq!(title.name.as_deref(), Some("No help file"));
    assert_eq!(screen.click(ids::NEXT), PageInput::Used);
    assert_eq!(
        screen.click(ids::CLOSE),
        PageInput::Press(DialogButton::Close)
    );
}

#[test]
fn a_link_and_the_point_after_it_stay_on_one_line() {
    let parts = vec![
        HelpPart::Text("aaaa ".to_owned()),
        HelpPart::Link {
            text: "bbbb".to_owned(),
            topic: Some(1),
            popup: false,
        },
        HelpPart::Text(". cc".to_owned()),
    ];
    let style = paper_style(10.0, 1.0);
    // "aaaa bbbb." is 50 px wide; the line holds 52 px.
    let mut builder = RichBuilder::new(&FakePainter, 52.0, None);
    builder.paragraph(&parts, &style);
    let text = builder.finish();
    assert_eq!(text.links.len(), 1);
    assert_eq!(text.links[0].rects.len(), 1);
    let line = style.line;
    assert!((text.height - 2.0 * line).abs() < 0.01, "{}", text.height);
    let rect = text.links[0].rects[0];
    assert!((rect.x - 25.0).abs() < 0.01 && (rect.width - 20.0).abs() < 0.01);
}
