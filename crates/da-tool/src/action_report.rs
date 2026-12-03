//! A text listing of the scripts, to check `ACTN` and `ANAM`.

use std::fmt::Write;

use da_formats::GameData;
use da_formats::action::Command;

pub fn actions_report(game: &GameData) -> String {
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");

    let total: usize = game.actions.values().map(Vec::len).sum();
    line(format!("ACTIONS ({total} in {} zones)", game.actions.len()));
    line("Opcodes and all 5 stored arguments are raw; unused arguments hold random values.".into());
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
                line(format!("      if  {}", describe(command)));
            }
            for command in &action.instructions {
                line(format!("      do  {}", describe(command)));
            }
        }
    }
    report
}

fn describe(command: &Command) -> String {
    let arguments: Vec<String> = command.arguments.iter().map(i16::to_string).collect();
    let mut text = format!("op {:2} ({})", command.opcode, arguments.join(", "));
    if !command.text.is_empty() {
        write!(text, "  {:?}", command.text).expect("writing to a String");
    }
    text
}
