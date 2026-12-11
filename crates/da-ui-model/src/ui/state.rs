//! The [`HudState`] of one frame, from `Play` and the state of the UI.

use da_frontend::{MAX_VOLUME, Play, UiAction, UiContext, Volume};

use super::Ui;
use crate::hud::{BubbleState, HudItem, HudState, ItemPrompts, SoundState, TouchState};
use crate::input::gamepad_ids::gamepad_family;
use crate::input::prompts::{action_prompt, legend_items};

/// The HUD of this frame. `game_frame` is left at 0: the caller sets it.
pub(super) fn hud_state(play: &Play, ui: &Ui) -> HudState {
    let hud = play.hud();
    let item = |tile: u16| HudItem {
        tile,
        name: play.item_name(tile).to_owned(),
        kind: play.item_kind(tile),
    };
    let input = ui.tracker.kind();
    let table = play.binding_table();
    let family = gamepad_family(ui.tracker.gamepad_id());
    let key_style = ui.platform.key_style();
    let prompt = |action| action_prompt(table, action, input, family, key_style);
    let bubble = hud.text.map(|text| BubbleState {
        scroll: text.scroll,
        last_scroll: text.last_scroll,
        text: text.text,
        anchor_x: text.anchor_x,
        anchor_y: text.anchor_y,
    });
    HudState {
        game_frame: 0,
        health_level: hud.health_level,
        health_points: hud.health_points,
        weapon: hud.weapon.map(item),
        items: hud.inventory.iter().map(|&tile| item(tile)).collect(),
        selected: hud.selected.map(|selected| selected.index),
        inventory_scroll: ui.inventory_scroll,
        input,
        legend: legend_items(input, table, family, key_style),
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
            muted: ui.muted,
            panel_open: false,
            volumes: Volume::CONTROLS
                .iter()
                .map(|&control| (control.name().to_owned(), play.volume(control)))
                .collect(),
            max_volume: MAX_VOLUME,
        },
        paused: play.paused(),
        bubble,
        touch: TouchState {
            walk: ui.pointers.walk_held(),
            attack_held: ui.pointers.attack_held(),
            attack_continues: play.ui_context() == UiContext::Text,
        },
        debug_zone: play.debug_mode().then(|| play.zone()),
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
