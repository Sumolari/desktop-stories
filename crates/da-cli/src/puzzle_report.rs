//! A text report of the puzzles, to check `PUZ2` and `PNAM`.

use std::fmt::Write;

use da_formats::GameData;

pub fn puzzles_report(game: &GameData) -> String {
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");

    line(format!("PUZZLES ({})", game.puzzles.len()));
    line("Kind, item class and mask are raw values. Texts are shown with their role.".into());
    for (number, puzzle) in &game.puzzles {
        let name = game
            .puzzle_names
            .get(usize::from(*number))
            .map_or("(no name)", String::as_str);
        let item = game
            .tile_names
            .get(&puzzle.item)
            .map_or("(no name)", String::as_str);
        line(format!(
            "\n{number:3} {name}  kind {:#x}  item class {}  mask {:#06x}  item {} {item}",
            puzzle.kind, puzzle.item_class, puzzle.unknown_mask, puzzle.item
        ));
        for (role, text) in [
            ("request", &puzzle.request),
            ("thanks ", &puzzle.thanks),
            ("offer  ", &puzzle.offer),
            ("extra  ", &puzzle.extra),
            ("fifth  ", &puzzle.fifth_text),
        ] {
            if !text.is_empty() {
                line(format!(
                    "    {role}  {}",
                    text.replace('\n', "\n             ")
                ));
            }
        }
    }
    report
}
