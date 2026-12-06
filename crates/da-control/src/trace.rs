//! The text trace of a run: one line for the start state and one for each outcome, with
//! the command, the state after it and the events. Two runs are the same when their
//! traces are the same.

use std::fmt::Write as _;

use da_engine::{Event, GameEnd, GameState, Outcome};
use da_formats::GameData;

/// A summary of `state` for a person or a model: the state line, then the names of the
/// zone, the weapon and the items, the text on the screen, and what the game waits for.
#[must_use]
pub fn summary(game: &GameData, state: &GameState) -> String {
    let world = &state.world;
    let item = |tile: u16| match game.tile_names.get(&tile) {
        Some(name) => format!("{tile} {name}"),
        None => tile.to_string(),
    };
    let mut lines = vec![
        state_text(state),
        format!(
            "zone {} {}",
            world.zone,
            game.zone_names.get(&world.zone).map_or("", String::as_str)
        ),
    ];
    let weapon = world
        .weapon
        .and_then(|number| game.characters.get(&number))
        .map_or("none".to_owned(), |character| character.name.clone());
    lines.push(format!("weapon: {weapon}"));
    let items: Vec<String> = world.inventory.iter().map(|&tile| item(tile)).collect();
    lines.push(format!("inventory: {}", items.join(", ")));
    if let Some(message) = &state.message {
        lines.push(format!(
            "text on the screen (press action to close): {:?}",
            message.text
        ));
    }
    if let Some((tile, at)) = state.found_item {
        lines.push(format!(
            "found item {} at {},{} (press action to take)",
            item(tile),
            at.x,
            at.y
        ));
    }
    if let Some(end) = world.ended {
        lines.push(format!(
            "game {}",
            if end == GameEnd::Won { "won" } else { "lost" }
        ));
    }
    lines.join("\n")
}

#[must_use]
pub fn start_line(start: &GameState) -> String {
    format!("start {}", state_text(start))
}

#[must_use]
pub fn outcome_line(outcome: &Outcome) -> String {
    let events: Vec<String> = outcome.events.iter().map(event_text).collect();
    format!(
        "{:<6} {} | {}",
        outcome.command.to_string(),
        state_text(&outcome.state),
        events.join(", ")
    )
}

fn state_text(state: &GameState) -> String {
    let hero = &state.world.hero;
    let items: Vec<String> = state.world.inventory.iter().map(u16::to_string).collect();
    let mut text = format!(
        "tick {:5} zone {:3} hero {:2},{:2} {:<10} health {:3} items [{}]",
        state.tick,
        state.world.zone,
        hero.position.x,
        hero.position.y,
        hero.heading.to_string(),
        state.world.health.value(),
        items.join(" "),
    );
    if !hero.visible {
        text.push_str(" hidden");
    }
    if state.wait > 0 {
        write!(text, " wait {}", state.wait).expect("writing to a String");
    }
    if state.message.is_some() {
        text.push_str(" message");
    }
    text
}

fn event_text(event: &Event) -> String {
    match event {
        Event::Moved { to } => format!("moved to {},{}", to.x, to.y),
        Event::Blocked { heading } => format!("blocked {heading}"),
        Event::ChangedZone { from, to } => format!("zone {from} -> {to}"),
        Event::ItemShown { item, at } => format!("item {item} shown at {},{}", at.x, at.y),
        Event::Pushed { from, to } => format!("pushed {},{} -> {},{}", from.x, from.y, to.x, to.y),
        Event::ActionStarted { zone, action } => format!("action {zone}/{action}"),
        Event::Said { text } => format!("says {text:?}"),
        Event::Sound { sound } => format!("sound {sound}"),
        Event::ProgramWave { resource } => format!("program wave {resource}"),
        Event::ItemAdded { item } => format!("item +{item}"),
        Event::ItemRemoved { item } => format!("item -{item}"),
        Event::NotImplemented { opcode } => format!("not implemented: instruction {opcode}"),
        Event::Wait { time, state } => {
            let hero = state.world.hero.position;
            format!("wait {} ms, hero {},{}", time.as_millis(), hero.x, hero.y)
        }
        Event::GameEnded { end } => format!(
            "game {}",
            match end {
                GameEnd::Won => "won",
                GameEnd::Lost => "lost",
            }
        ),
    }
}
