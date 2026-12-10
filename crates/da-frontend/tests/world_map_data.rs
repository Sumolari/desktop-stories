//! Checks of the world map data with the original game files. They are not in the
//! repository, so these tests are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use std::path::Path;
use std::time::Duration;

use da_engine::generator;
use da_formats::GameData;
use da_frontend::{CellMark, Play, Terrain};

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// At the start of the first new world, the hero is in the center town, and Marcus Brody
/// talks there. The original marks a cell as visited only after a zone change, so at the
/// start the game data has no visited cell. The map of the new UI shows the cell of the
/// hero as visited, with its text, and the game state does not change. The cells that are
/// not visited show no mark of a puzzle, a passage, a plan line or the goal.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_first_world_starts_in_the_center_town_with_only_the_hero_cell_visited() {
    let mut play = Play::new(load(), 0);
    play.start_world().unwrap();
    let map = play.world_map().expect("a world map");
    let hero = &map.cells[map.hero.index()];
    assert_eq!(hero.zone, Some(play.zone()));
    assert_eq!(hero.mark, Some(CellMark::Town));
    assert_eq!(hero.people, [791]);
    assert!(hero.visited);
    assert_eq!(hero.text.as_deref(), Some("Lucasio"));
    assert_eq!(map.cells.len(), generator::CELLS);
    let others = || {
        map.cells
            .iter()
            .enumerate()
            .filter(|&(index, _)| index != map.hero.index())
            .map(|(_, cell)| cell)
    };
    assert!(others().all(|cell| !cell.visited && cell.text.is_none()));
    assert!(others().all(|cell| matches!(
        cell.mark,
        None | Some(CellMark::Unvisited | CellMark::Town | CellMark::Plain)
    )));
    assert!(
        others().any(|cell| cell.mark == Some(CellMark::Unvisited)),
        "the cells of puzzles show the mark of a cell that is not visited"
    );
    let zones = map.cells.iter().filter(|cell| cell.zone.is_some()).count();
    assert!(zones > 1, "{zones} zones");
    let miniature = play.zone_miniature(play.zone(), 1).expect("a miniature");
    assert!(miniature.width > 0 && miniature.height > 0);
}

/// The texts of the map bubbles are strings 0xE00D to 0xE01A of the program.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_map_texts_are_strings_of_the_program() {
    let play = Play::new(load(), 0);
    let string = |number: u16| play.game().strings.get(&number).map(String::as_str);
    assert_eq!(string(0xE00D), Some("...¡resuelto! "));
    assert_eq!(string(0xE00E), Some("necesita "));
    assert_eq!(string(0xE013), Some("Lucasio"));
    assert_eq!(string(0xE014), Some("¡Has ganado!"));
    assert_eq!(string(0xE015), Some("desconocido.."));
    assert_eq!(string(0xE01A), Some("...abierto! "));
}

/// The terrains of the zones of the first world with the thresholds of the mockup
/// (decision 41): a mix with sand, forest, scrub and water.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_first_world_has_a_mix_of_terrains() {
    let mut play = Play::new(load(), 0);
    play.start_world().unwrap();
    let map = play.world_map().expect("a world map");
    let mut counts = [0_usize; Terrain::ALL.len()];
    for zone in map.cells.iter().filter_map(|cell| cell.zone) {
        let terrain = play.zone_terrain(zone).expect("a terrain");
        let index = Terrain::ALL.iter().position(|&other| other == terrain);
        counts[index.unwrap()] += 1;
    }
    assert_eq!(counts, [16, 9, 16, 3], "forest, scrub, sand, water");
}

/// The debug tools of the map (decision 42) in the first world: `give-map` gives the map,
/// `reveal-map` shows each zone on the map, and `unblock-teleporters` makes each
/// teleporter a teleport target.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_debug_tools_give_and_reveal_the_map_and_unblock_the_teleporters() {
    let mut play = Play::new(load(), 0);
    play.start_world().unwrap();
    let time = Duration::ZERO;
    assert!(!play.world_map().unwrap().has_map);
    assert!(play.debug_action("give-map", time));
    assert!(play.has_map() && play.world_map().unwrap().has_map);

    assert!(play.debug_action("reveal-map", time));
    let revealed = play.world_map().unwrap();
    let with_zone = || revealed.cells.iter().filter(|cell| cell.zone.is_some());
    assert!(with_zone().all(|cell| cell.visited));
    assert!(with_zone().all(|cell| cell.mark != Some(CellMark::Unvisited)));
    assert!(with_zone().filter(|cell| cell.text.is_some()).count() > 1);

    assert!(play.debug_action("reveal-map", time));
    assert!(play.debug_action("unblock-teleporters", time));
    let map = play.world_map().unwrap();
    let teleporters = map
        .cells
        .iter()
        .filter(|cell| cell.mark == Some(CellMark::Teleporter))
        .count();
    assert_eq!(teleporters, 3, "the 3 teleporters of the first world");
}
