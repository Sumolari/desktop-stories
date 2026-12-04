//! A text listing of the scripts, to check `ACTN`, `ANAM` and the opcode table.

use std::fmt::Write;

use da_formats::GameData;
use da_formats::action::Command;
use da_formats::character::sound_file_name;
use da_formats::opcode::{self, Certainty, OpcodeInfo};

type Lookup = fn(u16) -> Option<OpcodeInfo>;

pub fn actions_report(game: &GameData) -> String {
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");

    let total: usize = game.actions.values().map(Vec::len).sum();
    line(format!("ACTIONS ({total} in {} zones)", game.actions.len()));
    line("Marks: no mark = confirmed, ? = likely, ?? = unknown meaning.".into());
    for (title, lookup) in [
        ("CONDITIONS", opcode::condition as Lookup),
        ("INSTRUCTIONS", opcode::instruction as Lookup),
    ] {
        line(format!("\n{title}"));
        for number in 0..=u16::MAX {
            let Some(info) = lookup(number) else {
                if number > 64 {
                    break;
                }
                continue;
            };
            line(format!(
                "  {number:2}  {}{}({})  {}",
                info.name,
                mark(info.certainty),
                info.arguments.join(", "),
                info.evidence
            ));
        }
    }

    for (zone, actions) in &game.actions {
        let zone_name = game.zone_names.get(zone).map_or("", String::as_str);
        line(format!("\nZONE {zone:3}  {zone_name}"));
        for (index, action) in actions.iter().enumerate() {
            let name = u16::try_from(index)
                .ok()
                .and_then(|number| game.action_names.get(zone)?.get(&number))
                .map_or("", String::as_str);
            line(format!("  action {index:2}  {name}"));
            for command in &action.conditions {
                line(format!(
                    "      if  {}",
                    describe(command, opcode::condition, game)
                ));
            }
            for command in &action.instructions {
                line(format!(
                    "      do  {}",
                    describe(command, opcode::instruction, game)
                ));
            }
        }
    }
    report
}

fn mark(certainty: Certainty) -> &'static str {
    match certainty {
        Certainty::Confirmed => "",
        Certainty::Likely => "?",
        Certainty::Unknown => "??",
    }
}

fn describe(command: &Command, lookup: Lookup, game: &GameData) -> String {
    let mut text = match lookup(command.opcode) {
        None => {
            let arguments: Vec<String> = command.arguments.iter().map(i16::to_string).collect();
            format!("opcode {} ({})", command.opcode, arguments.join(", "))
        }
        Some(info) => {
            let arguments: Vec<String> = info
                .arguments
                .iter()
                .zip(command.arguments)
                .map(|(name, value)| {
                    let value = value_text(name, value, game);
                    if info.arguments.len() == 1 {
                        value
                    } else {
                        format!("{name} {value}")
                    }
                })
                .collect();
            format!(
                "{}{} {}",
                info.name,
                mark(info.certainty),
                arguments.join(", ")
            )
        }
    };
    if !command.text.is_empty() {
        write!(text, "  {:?}", command.text).expect("writing to a String");
    }
    text.trim_end().to_owned()
}

/// The value, with the item or sound name when the argument refers to one.
fn value_text(argument: &str, value: i16, game: &GameData) -> String {
    let name = u16::try_from(value).ok().and_then(|number| match argument {
        "item" | "tile" => game.tile_names.get(&number).cloned(),
        "sound" => game
            .sounds
            .get(usize::from(number))
            .map(|path| sound_file_name(path).to_owned()),
        _ => None,
    });
    match name {
        Some(name) => format!("{value} ({name})"),
        None => value.to_string(),
    }
}
