//! Model tests of About: the license link, the focus order, the scroll of the notices and
//! the lines of `white-space: pre-wrap`.

use super::*;
use crate::dialogs::DialogPlacement;
use crate::hud::{HudPainter, Symbol};
use crate::layout::{Viewport, compute_layout};

/// Text widths of half an em for each letter. The id is its [`TextMeasure::cache_id`].
struct FakePainter(Option<u64>);

impl TextMeasure for FakePainter {
    #[expect(clippy::cast_precision_loss, reason = "short test texts")]
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        text.chars().count() as f32 * style.size_px * 0.5
    }

    fn cache_id(&self) -> Option<u64> {
        self.0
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
    build_with(screen, notices, &FakePainter(None), None)
}

fn build_with(
    screen: &mut AboutScreen,
    notices: &str,
    painter: &FakePainter,
    hover: Option<WidgetId>,
) -> PageOut {
    let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
    let ctx = SheetCtx {
        layout: &layout,
        painter,
        placement: DialogPlacement::Popup,
        focus: None,
        hover,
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

/// The still part of the dialog is kept over a scroll and made again when the focus, the
/// pointer or the language changes: each build is as with a painter that keeps nothing.
#[test]
fn a_kept_dialog_is_as_a_new_one() {
    let notices = notices();
    let (mut kept, mut new) = (AboutScreen::new(), AboutScreen::new());
    let mut check = |code: Option<KeyCode>, hover: Option<WidgetId>| {
        if let Some(code) = code {
            kept.key(&ScreenKey::down(code));
            new.key(&ScreenKey::down(code));
        }
        let got = build_with(&mut kept, &notices, &FakePainter(Some(1)), hover);
        let want = build_with(&mut new, &notices, &FakePainter(None), hover);
        assert_eq!(got.part, want.part, "{code:?} {hover:?}");
        assert_eq!(got.hits, want.hits);
        assert_eq!(got.node, want.node);
        assert_eq!(kept.focus_order(), new.focus_order());
        assert!(kept.still.is_some() && new.still.is_none());
    };
    check(None, None);
    check(Some(KeyCode::ArrowDown), None);
    check(Some(KeyCode::Tab), None);
    check(Some(KeyCode::Tab), None);
    check(Some(KeyCode::ArrowDown), Some(ids::CLOSE));
    da_i18n::set_current(Language::Spanish);
    check(Some(KeyCode::ArrowDown), None);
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
    let lines = wrap_pre("aa bb cc\n\n  * dd ee", 40.0, &style, &FakePainter(None));
    // 5 px for each letter: "aa bb" is 25 px, "aa bb cc" is 40 px.
    assert_eq!(lines, ["aa bb cc", "", "  * dd", "ee"]);
}
