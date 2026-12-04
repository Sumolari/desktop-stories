//! The text trace of a run: one line for the start state and one for each outcome, with
//! the command, the state after it and the events. Two runs are the same when their
//! traces are the same.

use std::fmt::Write as _;

use da_engine::{Event, GameEnd, GameState, Outcome};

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
        "tick {:5} zone {:3} hero {:2},{:2} {:<5} health {:3} items [{}]",
        state.tick,
        state.world.zone,
        hero.position.x,
        hero.position.y,
        format!("{:?}", hero.facing).to_lowercase(),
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
        Event::Blocked { facing } => format!("blocked {facing:?}").to_lowercase(),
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
        Event::GameEnded { end } => format!(
            "game {}",
            match end {
                GameEnd::Won => "won",
                GameEnd::Lost => "lost",
            }
        ),
    }
}
