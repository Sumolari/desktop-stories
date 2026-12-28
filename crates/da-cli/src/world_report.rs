//! A text report of a generated world: the plan, the cells and the gate chain.

use std::fmt::Write;

use da_engine::generator::{GeneratedWorld, History, Point, SIDE};
use da_formats::GameData;

pub fn world_report(game: &GameData, world: &GeneratedWorld) -> String {
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");
    let item_name = |item: Option<u16>| {
        item.map_or_else(
            || "-".to_owned(),
            |item| {
                let name = game
                    .tile_names
                    .get(&item)
                    .map_or("(no name)", String::as_str);
                format!("{item} {name}")
            },
        )
    };
    let puzzle_name = |puzzle: Option<u16>| {
        puzzle.map_or_else(
            || "-".to_owned(),
            |puzzle| {
                let name = game
                    .puzzle_names
                    .get(usize::from(puzzle))
                    .map_or("(no name)", String::as_str);
                format!("{puzzle} {name}")
            },
        )
    };

    line(format!(
        "WORLD  seed {}  center ({}, {})  goal {}  goal item {}",
        world.seed,
        world.center.x,
        world.center.y,
        puzzle_name(Some(world.goal)),
        item_name(world.goal_item)
    ));
    let cells = world.yoda.as_ref().map_or(&world.cells[..], |yoda| {
        line(format!("PLANET {}", yoda.planet));
        yoda.planet_cells.as_slice()
    });
    line("\nPLAN (marks; . is free)".into());
    for y in 0..SIDE {
        let marks: Vec<String> = (0..SIDE)
            .map(|x| match world.plan[Point { x, y }.index()] {
                0 => "  .".to_owned(),
                mark => format!("{mark:3}"),
            })
            .collect();
        line(format!("  {}", marks.join(" ")));
    }
    line("\nZONE KINDS (the kind that each cell asked for; . is no zone)".into());
    for y in 0..SIDE {
        let kinds: Vec<String> = (0..SIDE)
            .map(|x| match cells[Point { x, y }.index()].kind {
                Some(kind) if cells[Point { x, y }.index()].zone.is_some() => {
                    format!("{kind:2}")
                }
                _ => " .".to_owned(),
            })
            .collect();
        line(format!("  {}", kinds.join(" ")));
    }
    line("\nCELLS WITH A ZONE".into());
    for (index, cell) in cells.iter().enumerate() {
        let Some(zone) = cell.zone else {
            continue;
        };
        let point = Point::from_index(index);
        let name = game
            .zone_names
            .get(&zone)
            .map_or("(no name)", String::as_str);
        let mut text = format!(
            "  ({}, {})  zone {zone:3} {name:<14} kind {:>2}",
            point.x,
            point.y,
            cell.kind
                .map_or_else(|| "-".to_owned(), |kind| kind.to_string())
        );
        if !cell.has_zone_pointer {
            text.push_str("  (no zone pointer)");
        }
        if let Some(gate) = cell.gate {
            write!(text, "  gate {gate}").expect("writing to a String");
        }
        for (role, item) in [
            ("needs", cell.needed_item),
            ("gives", cell.given_item),
            ("character", cell.hotspot_item),
        ] {
            if item.is_some() {
                write!(text, "  {role} {}", item_name(item)).expect("writing to a String");
            }
        }
        line(text);
    }
    line("\nGATE PUZZLES (gate order, then the goal)".into());
    for (gate, puzzle) in world.gate_puzzles.iter().enumerate() {
        line(format!("  {gate:2}  {}", puzzle_name(*puzzle)));
    }
    report + &history_report(world)
}

/// The history that the world writes, as lists and as the `DESKADV.INI` lines of the
/// original.
fn history_report(world: &GeneratedWorld) -> String {
    let mut report = format!(
        "\nHISTORY TO WRITE  zones {:?}  recent goals {:?}  keys {:?}\n\nDESKADV.INI [GameData]\n",
        world.history.used_zones, world.history.recent_goals, world.history_keys
    );
    for (key, value) in History::entries(world) {
        writeln!(report, "{key}={value}").expect("writing to a String");
    }
    report
}
