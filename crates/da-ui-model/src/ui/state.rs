//! The [`HudState`] of one frame, from `Play` and the state of the UI.

use da_frontend::{MAX_VOLUME, Play, UiAction, UiContext, Volume};

use super::Ui;
use crate::hud::{AttackMode, BubbleState, HudItem, HudState, ItemPrompts, SoundState, TouchState};
use crate::input::prompts::{action_prompt, legend_items};

/// The HUD of this frame. `game_frame` and `game_walls` are left empty: the caller sets them.
pub(super) fn hud_state(play: &Play, ui: &Ui) -> HudState {
    let hud = play.hud();
    let item = |tile: u16| HudItem {
        tile,
        name: play.item_name(tile).to_owned(),
        kind: play.item_kind(tile),
    };
    let input = ui.tracker.kind();
    let table = play.binding_table();
    let family = ui.pad_family(ui.tracker.gamepad_id());
    let key_style = ui.platform.key_style();
    let prompt = |action| action_prompt(table, action, input, family, key_style);
    let name_of = |tile| play.item_name(tile).to_owned();
    let bubble = hud.text.map(|text| {
        let placeholder = crate::mention::Mention::new(text.item, name_of);
        BubbleState {
            scroll: text.scroll,
            last_scroll: text.last_scroll,
            text: crate::mention::mark(&text.text, Some(&placeholder), &|name| {
                play.mention_named(name)
            }),
            anchor_x: text.anchor_x,
            anchor_y: text.anchor_y,
        }
    });
    HudState {
        game_frame: 0,
        game_walls: None,
        health_level: hud.health_level,
        health_points: hud.health_points,
        health_roll: None,
        weapon: hud.weapon.map(item),
        items: hud.inventory.iter().map(|&tile| item(tile)).collect(),
        selected: hud.selected.map(|selected| selected.index),
        inventory_scroll: ui.inventory_scroll,
        input,
        legend: mouse_push(legend_items(input, table, family, key_style), play),
        item_prompts: ItemPrompts {
            previous: prompt(UiAction::PreviousItem),
            next: prompt(UiAction::NextItem),
            use_item: prompt(UiAction::UseItem),
        },
        map_prompt: prompt(UiAction::Map),
        journal_prompt: prompt(UiAction::Journal),
        continue_prompt: prompt(UiAction::Interact),
        map_available: play.has_map(),
        sound: SoundState {
            muted: play.muted(),
            panel_open: false,
            volumes: Volume::CONTROLS
                .iter()
                .map(|&control| {
                    let name = da_i18n::text(match control {
                        Volume::Overall => "hud-volume-overall",
                        Volume::Music => "options-volume-music",
                        Volume::Effects => "options-volume-effects",
                    });
                    (name.to_owned(), play.volume(control))
                })
                .collect(),
            max_volume: MAX_VOLUME,
        },
        paused: play.paused(),
        push_mode: ui.remote_push_mode(),
        bubble,
        touch: touch_state(ui, play, hud.weapon.is_some(), hud.found_item.is_some()),
        debug_zone: play.debug_mode().then(|| play.zone()),
        title_art: ui.title_art,
        frame_graph: None,
        hover: ui.hover.current(),
        focus: ui.focus,
        drag: ui.pointers.drag(),
        tooltip: ui
            .pointers
            .drag()
            .map(|drag| drag.item)
            .or(ui.tooltip.map(|(item, _)| item)),
    }
}

fn touch_state(ui: &Ui, play: &Play, has_weapon: bool, found_item: bool) -> TouchState {
    let pushes = ui.pointers.attack_action().map_or_else(
        || play.hero_faces_pushable(),
        |action| action == UiAction::Push,
    );
    TouchState {
        walk: ui.pointers.walk_held(),
        knob: ui.pointers.knob(),
        attack_held: ui.pointers.attack_held(),
        attack: AttackMode::first(&[
            (play.ui_context() == UiContext::Text, AttackMode::Continue),
            (found_item, AttackMode::Take),
            (pushes, AttackMode::Push),
            (has_weapon, AttackMode::Attack),
        ]),
    }
}

/// Next to a pushable object the right mouse button pushes (answer E1): its legend item
/// says so.
fn mouse_push(
    mut legend: Vec<crate::input::prompts::LegendItem>,
    play: &Play,
) -> Vec<crate::input::prompts::LegendItem> {
    if play.hero_faces_pushable() {
        for item in &mut legend {
            if item.symbol
                == crate::input::prompts::PromptSymbol::Mouse(
                    crate::input::symbols::MouseSymbol::Right,
                )
            {
                item.text = da_i18n::text("prompt-push");
            }
        }
    }
    legend
}
