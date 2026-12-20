//! The pointers of the game screen: what each press took (a HUD element or the play area),
//! the walk pad and Attack (hold controls, one finger each), item drag and drop, and the
//! volume sliders. A port of `followPointer` and `heldAction` of
//! `web/ui/parts/touch-controls.js` and of the drag of `web/ui/parts/inventory.js`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use da_frontend::{ItemKind, MAX_VOLUME, Play, UiAction, UiContext, Volume};
use da_input::{Change, Device, Direction8, Transition};

use crate::hit::{HitMap, HitShape};
use crate::hud::{self, DragState, HudTarget, WalkHeld};
use crate::input::fling::{Fling, Glide};
use crate::input::pad_math::{PAD_CENTER, direction_parts, pad_direction, walk_action};
use crate::input::play_point::play_area_pixel;
use crate::input::to_core::{CoreInput, PlayAreaGeometry, PointerSample};
use crate::input::{PointerButton, PointerKind, PointerPhase};
use crate::{IntRect, PointF};

/// The device of the walk pad and of the Attack button. The web host uses
/// `Device::program(0)`, the UI buttons `Device::program(3)`.
const WALK_PAD_DEVICE: Device = Device::program(1);
const ATTACK_DEVICE: Device = Device::program(2);

/// A press on an item becomes a drag after this move, in CSS px (`DRAG_START_PX`).
const DRAG_START: f32 = 6.0;

/// The device of the scroll of the speech bubble by a finger (the UI buttons).
const BUBBLE_DEVICE: Device = Device::program(3);

/// What the press of one pointer took.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Capture {
    PlayArea,
    Item {
        index: usize,
        start: PointF,
        dragging: bool,
    },
    WalkPad,
    Attack,
    Volume(usize),
    /// A button: it acts at the release over it.
    Button(HudTarget),
    /// A finger on the speech bubble: a tap continues, a drag scrolls the text one line
    /// for each line of the move. `anchor` is the y of the last line step, in device px.
    Bubble {
        anchor: f32,
        dragging: bool,
    },
    /// A press on nothing.
    Nothing,
}

/// What the pointer code needs from the UI.
pub(super) struct Ctx<'a> {
    pub play: &'a mut Play,
    pub core_input: &'a mut CoreInput,
    pub hits: &'a HitMap,
    /// The clear view in device px; `None` without a play area.
    pub view: Option<IntRect>,
    pub dpr: f64,
    /// `HudOut::bubble_step` of the last frame.
    pub bubble_step: Option<f32>,
}

impl Ctx<'_> {
    fn target(&self, point: PointF) -> Option<HudTarget> {
        match self.hits.hit_test(point) {
            Some(id) => hud::target(id),
            None => self
                .view
                .is_some_and(|view| view.contains(point))
                .then_some(HudTarget::View),
        }
    }

    fn geometry(&self) -> Option<PlayAreaGeometry> {
        #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
        let dpr = self.dpr as f32;
        self.view.map(|view| PlayAreaGeometry { view, dpr })
    }

    fn send_to_play_area(&mut self, sample: PointerSample) {
        if let Some(area) = self.geometry() {
            self.core_input
                .play_area
                .pointer(&mut *self.play, sample, area);
        }
    }

    fn shape(&self, id: crate::WidgetId) -> Option<HitShape> {
        self.hits.region(id).map(|region| region.shape)
    }
}

/// The state of all pointers of the game screen.
#[derive(Clone, Debug, Default)]
pub(super) struct Pointers {
    captures: HashMap<u64, Capture>,
    /// Hovering pointers (mouse, pen) over the play area.
    pub(super) in_view: HashSet<u64>,
    /// The walk direction that the pad holds now.
    walk: Option<Direction8>,
    /// The press on the walk pad started on its center circle: the circle is a stick that
    /// follows the finger (the user, 2026-12-13).
    stick: bool,
    /// Where the stick is, in thousandths of the pad size from the pad center.
    knob: [i16; 2],
    /// The action that the Attack button holds now.
    attack: Option<UiAction>,
    drag: Option<DragState>,
    /// The moves of a finger that scrolls the speech bubble.
    bubble_fling: Fling,
    /// The scroll of the speech bubble after the finger lifted, and the part of a line step
    /// that it has moved, in device px.
    bubble_glide: Option<(Glide, f32)>,
}

impl Pointers {
    /// The held quarters of the walk pad, for the HUD.
    pub fn walk_held(&self) -> WalkHeld {
        let mut held = WalkHeld::default();
        for part in self.walk.map_or_default(direction_parts) {
            match part {
                Direction8::Up => held.up = true,
                Direction8::Right => held.right = true,
                Direction8::Down => held.down = true,
                Direction8::Left => held.left = true,
                _ => {}
            }
        }
        held
    }

    /// Where the stick of the walk pad is, in thousandths of the pad size from its center.
    pub const fn knob(&self) -> [i16; 2] {
        self.knob
    }

    pub const fn attack_held(&self) -> bool {
        self.attack.is_some()
    }

    /// The action that the Attack button holds now, if a finger holds it.
    pub const fn attack_action(&self) -> Option<UiAction> {
        self.attack
    }

    pub const fn drag(&self) -> Option<DragState> {
        self.drag
    }

    /// Forgets the presses after a new layout (the regions moved). Held controls stay
    /// held until [`Self::release_all`].
    pub fn forget(&mut self) {
        self.captures
            .retain(|_, capture| matches!(capture, Capture::WalkPad | Capture::Attack));
        self.in_view.clear();
        self.drag = None;
    }

    /// Ends all presses: the window lost the focus.
    pub fn release_all(&mut self, play: &mut Play, time: Duration) {
        self.set_walk(play, None, time);
        self.stick = false;
        self.knob = [0; 2];
        self.set_attack(play, None, time);
        self.captures.clear();
        self.in_view.clear();
        self.drag = None;
    }

    /// Gives one pointer event to its owner. Returns the HUD element that a click (press
    /// and release on it) activates.
    pub fn event(&mut self, ctx: &mut Ctx<'_>, sample: PointerSample) -> Option<HudTarget> {
        match sample.phase {
            PointerPhase::Down => {
                self.down(ctx, sample);
                None
            }
            PointerPhase::Move => {
                self.moved(ctx, sample);
                None
            }
            PointerPhase::Up => self.up(ctx, sample, false),
            PointerPhase::Cancel => self.up(ctx, sample, true),
            PointerPhase::Leave => {
                if !self.captures.contains_key(&sample.id) && self.in_view.remove(&sample.id) {
                    ctx.send_to_play_area(sample);
                }
                None
            }
        }
    }

    /// The next part of the glide of the speech bubble (`input::fling`): one line of the
    /// core for each `Ctx::bubble_step` of the glide.
    pub fn glide_bubble(&mut self, ctx: &mut Ctx<'_>, time: Duration) {
        let Some((mut glide, mut moved)) = self.bubble_glide.take() else {
            return;
        };
        let (Some(step), Some(delta)) = (ctx.bubble_step, glide.step(time)) else {
            return;
        };
        moved += delta;
        while moved >= step {
            moved -= step;
            press(ctx.play, UiAction::ScrollDown, time);
        }
        while moved <= -step {
            moved += step;
            press(ctx.play, UiAction::ScrollUp, time);
        }
        self.bubble_glide = Some((glide, moved));
    }

    fn down(&mut self, ctx: &mut Ctx<'_>, sample: PointerSample) {
        if self.captures.contains_key(&sample.id) {
            return;
        }
        // A touch stops a glide, as on iOS.
        self.bubble_glide = None;
        let point = point(sample);
        let primary = sample.button == PointerButton::Primary;
        let capture = match ctx.target(point) {
            Some(HudTarget::View) => {
                self.in_view.remove(&sample.id);
                ctx.send_to_play_area(sample);
                Capture::PlayArea
            }
            Some(HudTarget::Item(index)) if primary => Capture::Item {
                index,
                start: point,
                dragging: false,
            },
            // A new press takes the walk pad and Attack from an old press: the browser can
            // lose the release of a finger (a turn of the phone), and the control must not
            // stay taken.
            Some(HudTarget::WalkPad) if primary => {
                if let Some(old) = self.owner(Capture::WalkPad) {
                    self.captures.remove(&old);
                }
                self.stick = pad_geometry(ctx).is_some_and(|(center, size)| {
                    (point.x - center.x).hypot(point.y - center.y) < PAD_CENTER * size
                });
                self.aim(ctx, point, sample.time);
                Capture::WalkPad
            }
            Some(HudTarget::Attack) if primary => {
                if let Some(old) = self.owner(Capture::Attack) {
                    self.captures.remove(&old);
                    self.set_attack(ctx.play, None, sample.time);
                }
                let action = if ctx.play.ui_context() == UiContext::Text {
                    UiAction::Interact
                } else if ctx.play.hero_faces_pushable() {
                    // Answer E2: hold it and walk to push or pull, with no attack.
                    UiAction::Push
                } else {
                    UiAction::Attack
                };
                // With no weapon the dimmed button takes the press and does nothing, but a
                // found item is taken with the attack button also with no weapon.
                let hud = ctx.play.hud();
                if action != UiAction::Attack || hud.weapon.is_some() || hud.found_item.is_some() {
                    self.set_attack(ctx.play, Some(action), sample.time);
                }
                Capture::Attack
            }
            Some(HudTarget::Volume(index)) if primary => {
                slide(ctx, index, point);
                Capture::Volume(index)
            }
            Some(HudTarget::BubbleContinue) if primary && sample.kind != PointerKind::Mouse => {
                self.bubble_fling = Fling::default();
                Capture::Bubble {
                    anchor: point.y,
                    dragging: false,
                }
            }
            Some(target) if primary => Capture::Button(target),
            _ => Capture::Nothing,
        };
        self.captures.insert(sample.id, capture);
    }

    fn moved(&mut self, ctx: &mut Ctx<'_>, sample: PointerSample) {
        let point = point(sample);
        match self.captures.get(&sample.id).copied() {
            Some(Capture::PlayArea) => ctx.send_to_play_area(sample),
            Some(Capture::Item {
                index,
                start,
                dragging,
            }) => {
                #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
                let threshold = DRAG_START * ctx.dpr as f32;
                if dragging || (point.x - start.x).hypot(point.y - start.y) >= threshold {
                    self.captures.insert(
                        sample.id,
                        Capture::Item {
                            index,
                            start,
                            dragging: true,
                        },
                    );
                    let over_weapon =
                        is_weapon(ctx.play, index) && ctx.target(point) == Some(HudTarget::Weapon);
                    self.drag = Some(DragState {
                        item: index,
                        at: point,
                        over_weapon,
                    });
                }
            }
            Some(Capture::WalkPad) => self.aim(ctx, point, sample.time),
            Some(Capture::Volume(index)) => slide(ctx, index, point),
            Some(Capture::Bubble { anchor, dragging }) => {
                #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
                let dpr = ctx.dpr as f32;
                let tap = crate::input::tap::TAP_MAX_DISTANCE * dpr;
                if !dragging && (point.y - anchor).abs() <= tap {
                    return;
                }
                let Some(step) = ctx.bubble_step else {
                    return;
                };
                self.bubble_fling.track(sample.time, point.y);
                let mut anchor = anchor;
                // The text follows the finger: a move up shows the next lines.
                while anchor - point.y >= step {
                    anchor -= step;
                    press(ctx.play, UiAction::ScrollDown, sample.time);
                }
                while point.y - anchor >= step {
                    anchor += step;
                    press(ctx.play, UiAction::ScrollUp, sample.time);
                }
                self.captures.insert(
                    sample.id,
                    Capture::Bubble {
                        anchor,
                        dragging: true,
                    },
                );
            }
            Some(Capture::Attack | Capture::Button(_) | Capture::Nothing) => {}
            None => {
                if !sample.kind.hovers() {
                    return;
                }
                if ctx.target(point) == Some(HudTarget::View) {
                    self.in_view.insert(sample.id);
                    ctx.send_to_play_area(sample);
                } else if self.in_view.remove(&sample.id) {
                    ctx.send_to_play_area(PointerSample {
                        phase: PointerPhase::Leave,
                        ..sample
                    });
                }
            }
        }
    }

    fn up(&mut self, ctx: &mut Ctx<'_>, sample: PointerSample, cancel: bool) -> Option<HudTarget> {
        let capture = self.captures.remove(&sample.id)?;
        let point = point(sample);
        match capture {
            Capture::PlayArea => {
                ctx.send_to_play_area(sample);
                None
            }
            Capture::Item {
                index,
                dragging: false,
                ..
            } => (!cancel && ctx.target(point) == Some(HudTarget::Item(index)))
                .then_some(HudTarget::Item(index)),
            Capture::Item { index, .. } => {
                self.drag = None;
                if !cancel {
                    drop_item(ctx, index, point, sample.time);
                }
                None
            }
            Capture::WalkPad => {
                self.set_walk(ctx.play, None, sample.time);
                self.stick = false;
                self.knob = [0; 2];
                None
            }
            Capture::Attack => {
                self.set_attack(ctx.play, None, sample.time);
                None
            }
            Capture::Button(target) => {
                (!cancel && ctx.target(point) == Some(target)).then_some(target)
            }
            Capture::Bubble { dragging, .. } => {
                #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
                let dpr = ctx.dpr as f32;
                if dragging && !cancel {
                    self.bubble_glide = std::mem::take(&mut self.bubble_fling)
                        .release(sample.time, dpr)
                        .map(|glide| (glide, 0.0));
                }
                (!cancel && !dragging && ctx.target(point) == Some(HudTarget::BubbleContinue))
                    .then_some(HudTarget::BubbleContinue)
            }
            Capture::Volume(_) | Capture::Nothing => None,
        }
    }

    fn owner(&self, wanted: Capture) -> Option<u64> {
        self.captures
            .iter()
            .find(|(_, capture)| **capture == wanted)
            .map(|(&id, _)| id)
    }

    /// Walks in the direction of `point` from the center of the pad. On a stick press the
    /// stick goes to `point`, at most to the edge of the pad.
    fn aim(&mut self, ctx: &mut Ctx<'_>, point: PointF, time: Duration) {
        let Some((center, size)) = pad_geometry(ctx) else {
            return;
        };
        #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
        let dpr = ctx.dpr as f32;
        let (dx, dy) = (point.x - center.x, point.y - center.y);
        let direction = pad_direction(dx, dy, size, dpr);
        self.set_walk(ctx.play, direction, time);
        if self.stick {
            let reach = (0.5 - PAD_CENTER) * size;
            let scale = (reach / dx.hypot(dy).max(f32::EPSILON)).min(1.0);
            #[expect(clippy::cast_possible_truncation, reason = "at most ±500")]
            let part = |d: f32| (d * scale / size * 1000.0).round() as i16;
            self.knob = [part(dx), part(dy)];
        }
    }

    /// Holds the walk `direction` on the pad device, so that each press has one release.
    fn set_walk(&mut self, play: &mut Play, direction: Option<Direction8>, time: Duration) {
        if direction == self.walk {
            return;
        }
        if let Some(old) = self.walk {
            hold(play, WALK_PAD_DEVICE, walk_action(old), Change::Up, time);
        }
        if let Some(new) = direction {
            hold(play, WALK_PAD_DEVICE, walk_action(new), Change::Down, time);
        }
        self.walk = direction;
    }

    fn set_attack(&mut self, play: &mut Play, action: Option<UiAction>, time: Duration) {
        if action == self.attack {
            return;
        }
        if let Some(old) = self.attack {
            hold(play, ATTACK_DEVICE, old, Change::Up, time);
        }
        if let Some(new) = action {
            hold(play, ATTACK_DEVICE, new, Change::Down, time);
        }
        self.attack = action;
    }
}

/// The center and the size of the walk pad, in device px.
fn pad_geometry(ctx: &Ctx<'_>) -> Option<(PointF, f32)> {
    let shape = ctx.shape(hud::widget_id::WALK_PAD)?;
    let size = match shape {
        HitShape::Rect(rect) => {
            #[expect(clippy::cast_precision_loss, reason = "screen sizes are small")]
            let side = rect.width.min(rect.height) as f32;
            side
        }
        HitShape::Circle { radius, .. } => radius * 2.0,
        HitShape::Sector { outer_radius, .. } => outer_radius * 2.0,
    };
    Some((shape.center(), size))
}

fn press(play: &mut Play, action: UiAction, time: Duration) {
    hold(play, BUBBLE_DEVICE, action, Change::Down, time);
    hold(play, BUBBLE_DEVICE, action, Change::Up, time);
}

fn hold(play: &mut Play, device: Device, action: UiAction, change: Change, time: Duration) {
    play.input(Transition {
        device,
        action: action.play_action(),
        change,
        time,
    });
}

const fn point(sample: PointerSample) -> PointF {
    PointF {
        x: sample.x,
        y: sample.y,
    }
}

fn is_weapon(play: &Play, index: usize) -> bool {
    play.inventory()
        .get(index)
        .is_some_and(|&tile| play.item_kind(tile) == ItemKind::Weapon)
}

/// The drop of a dragged item: on the clear view the item is used at that point; a weapon
/// on the weapon box is equipped.
fn drop_item(ctx: &mut Ctx<'_>, index: usize, point: PointF, time: Duration) {
    match ctx.target(point) {
        Some(HudTarget::Weapon) if is_weapon(ctx.play, index) => {
            ctx.play.use_item_on_hero(index, time);
        }
        Some(HudTarget::View) => {
            if let Some(view) = ctx.view {
                let (x, y) = play_area_pixel(point.x, point.y, view);
                ctx.play.use_item_at(index, x, y, time);
            }
        }
        _ => {}
    }
}

/// Sets the volume slider `index` from the pointer place across its region.
fn slide(ctx: &mut Ctx<'_>, index: usize, point: PointF) {
    let id = crate::WidgetId(hud::widget_id::VOLUME_FIRST.0 + index as u64);
    let Some(HitShape::Rect(rect)) = ctx.shape(id) else {
        return;
    };
    #[expect(clippy::cast_precision_loss, reason = "screen sizes are small")]
    let fraction = (point.x - rect.x as f32) / rect.width.max(1) as f32;
    set_volume(
        ctx.play,
        index,
        f64::from(fraction.clamp(0.0, 1.0)) * f64::from(MAX_VOLUME),
    );
}

/// Sets the volume `index` (in the order of `Volume::CONTROLS`) to `value` (0 to
/// `MAX_VOLUME`).
pub(super) fn set_volume(play: &mut Play, index: usize, value: f64) {
    if let Some(&control) = Volume::CONTROLS.get(index) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the value is clamped to 0 to 100 first"
        )]
        let percent = value.round().clamp(0.0, f64::from(MAX_VOLUME)) as u8;
        play.set_volume(control, percent);
    }
}

/// Changes the volume `index` by `step`.
pub(super) fn change_volume(play: &mut Play, index: usize, step: i16) {
    if let Some(&control) = Volume::CONTROLS.get(index) {
        let value = i16::from(play.volume(control)) + step;
        set_volume(play, index, f64::from(value));
    }
}
