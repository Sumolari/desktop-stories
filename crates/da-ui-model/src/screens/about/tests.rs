//! Model tests of About: the license link, the focus order, the scroll of the notices and
//! the lines of `white-space: pre-wrap`.

use super::*;
use crate::dialogs::DialogPlacement;
use crate::hud::{HudPainter, Symbol};
use crate::layout::{Viewport, compute_layout};

/// Text widths of half an em for each letter.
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

fn notices() -> String {
    (0..80)
        .map(|index| format!("Notice line {index}."))
        .collect::<Vec<_>>()
        .join("\n")
}

fn build(screen: &mut AboutScreen, notices: &str) -> PageOut {
    let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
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
    screen.build(&AboutView {
        sheet: &ctx,
        notices,
    })
}

#[test]
fn the_license_link_asks_the_host_to_open_it() {
    let mut screen = AboutScreen::new();
    let out = build(&mut screen, &notices());
    assert_eq!(
        screen.focus_order(),
        [ids::CLOSE, ids::LICENSE, ids::NOTICES]
    );
    assert!(out.hits.iter().any(|hit| hit.id == ids::LICENSE));
    assert_eq!(
        screen.click(ids::LICENSE),
        PageInput::Request(HostRequest::OpenUrl(LICENSE_URL.to_owned()))
    );
    screen.key(&ScreenKey::down(KeyCode::Tab));
    screen.key(&ScreenKey::down(KeyCode::Tab));
    assert_eq!(screen.focus(), Some(ids::LICENSE));
    assert_eq!(
        screen.key(&ScreenKey::down(KeyCode::Enter)),
        PageInput::Request(HostRequest::OpenUrl(LICENSE_URL.to_owned()))
    );
    assert_eq!(
        screen.a11y_action(&A11yAction::Activate(ids::CLOSE)),
        PageInput::Press(DialogButton::Close)
    );
    let link = find(&out.node, ids::LICENSE).expect("the link node");
    assert_eq!(link.role, A11yRole::Link);
    assert_eq!(link.name.as_deref(), Some(LICENSE_NAME));
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

#[test]
fn the_notices_scroll_inside_their_limits() {
    let mut screen = AboutScreen::new();
    build(&mut screen, &notices());
    let max = screen.scroll().max();
    assert!(max > 0.0);
    screen.key(&ScreenKey::down(KeyCode::End));
    assert!((screen.scroll().offset() - max).abs() < 0.01);
    screen.pad(FocusDirection::Down);
    assert!((screen.scroll().offset() - max).abs() < 0.01);
    screen.key(&ScreenKey::down(KeyCode::Home));
    assert!(screen.scroll().offset().abs() < f32::EPSILON);
    let rect = screen.notices_rect;
    assert_eq!(
        screen.wheel(rect.center(), 1.0, WheelUnit::Lines),
        PageInput::Used
    );
    assert_eq!(
        screen.wheel(PointF::new(1.0, 1.0), 1.0, WheelUnit::Lines),
        PageInput::Unused
    );
}

#[test]
fn pre_wrap_keeps_line_ends_and_indents_and_breaks_long_lines() {
    let style = josefin(10.0, 1.0);
    let lines = wrap_pre("aa bb cc\n\n  * dd ee", 40.0, &style, &FakePainter);
    // 5 px for each letter: "aa bb" is 25 px, "aa bb cc" is 40 px.
    assert_eq!(lines, ["aa bb cc", "", "  * dd", "ee"]);
}
