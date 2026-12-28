//! One play without a window, in this process.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use da_engine::GameState;
use da_formats::{GameData, GameKind};
use da_frontend::Play;
use da_pilot::{Pilot, Plan, files};
use da_player::Player;
use da_ui_host::UiHost;
use da_ui_model::layout::Viewport;
use da_ui_model::ui::Platform;

/// The size of the window of the Mac app.
const SIZE: (f64, f64, f64) = (1100.0, 804.0, 2.0);

fn clock() -> f64 {
    0.0
}

fn game(kind: GameKind) -> Result<Play, String> {
    let edition = match kind {
        GameKind::Indy => da_test_data::INDY_SPANISH,
        GameKind::Yoda => da_test_data::YODA_SPANISH,
    };
    let read = |name: &str| edition.try_read(name).map_err(|error| error.to_string());
    let data = GameData::from_bytes(&read(edition.data)?, &read(edition.program)?)
        .map_err(|error| format!("the game files: {error}"))?;
    let mut play = Play::new(data, 0);
    play.load_profile("");
    if let Ok(help) = read(edition.help) {
        play.add_help_file(&help)?;
    }
    Ok(play)
}

fn ui() -> UiHost {
    let mut host = UiHost::new(Platform::MacOs, clock, false);
    let (width, height, dpr) = SIZE;
    host.set_viewport(Viewport::new(width, height, dpr));
    host
}

pub fn play(folder: &Path) -> Result<(), String> {
    let wrong = |error: std::io::Error| format!("{}: {error}", folder.display());
    let text = fs::read_to_string(folder.join(files::PLAN)).map_err(wrong)?;
    let mut play = game(Plan::from_text(&text)?.game)?;
    let mut host = ui();
    let start = Instant::now();
    let mut pilot = Pilot::start(folder, &mut play, Duration::ZERO).map_err(wrong)?;
    while !pilot.done() {
        pilot
            .frame(&mut host, &mut play, start.elapsed())
            .map_err(wrong)?;
        host.take_requests();
        host.take_a11y();
    }
    Ok(())
}

/// The parts of the state that tell why a hero does not move.
fn describe(state: &GameState) -> String {
    format!(
        "tick {}, zone {}, hero {:?}, {:?}, health value {}, items {:?}, weapon {:?}, script {:?}, \
         wait {}, message {:?}, found item {:?}, slide {:?}, leaving {:?}, {:?}, zone counter {}, \
         actions {:?}",
        state.tick,
        state.world.zone,
        state.world.hero,
        state.world.health,
        state.world.health.value(),
        state.world.inventory,
        state.world.weapon,
        state.script,
        state.wait,
        state.message,
        state.found_item,
        state.edge_slide,
        state.leaving,
        state.controls,
        state.world.zone_state().counter,
        state.world.zone_state().actions_enabled,
    )
}

/// `zones`: the numbers of the zones to show at the end.
pub fn replay(folder: &Path, zones: &[&str]) -> Result<(), String> {
    let read = |name: &str| {
        fs::read_to_string(folder.join(name)).map_err(|error| format!("{name}: {error}"))
    };
    let plan = Plan::from_text(&read(files::PLAN)?)?;
    let mut game = game(plan.game)?;
    let found = da_pilot::replay(&plan, &read(files::RECORD)?, &mut ui(), &mut game);
    if let Some(state) = game.game_state() {
        for zone in zones {
            let zone = zone.parse().map_err(|_| format!("no zone {zone}"))?;
            println!("{}", Player::draw_zone(game.game(), state, zone));
            println!("{}", Player::probe_push(game.game(), state, zone));
        }
        if !zones.is_empty() {
            println!("{}", Player::draw_map(game.game(), state));
        }
        println!("{}", describe(state));
        println!("needs: {}", Player::explain(game.game(), state));
    }
    if let Some(tick) = found.different_at {
        return Err(format!(
            "different at tick {tick}, the same until tick {}",
            found.same_until
        ));
    }
    println!("the same until tick {}", found.same_until);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use da_pilot::{Ending, PlayResult, Speed};

    use super::*;

    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_pilot_wins_a_world_and_its_record_gives_the_same_play() {
        let folder = won(GameKind::Indy, 3);
        replay(&folder, &[]).expect("the same play");

        let record = fs::read_to_string(folder.join(files::RECORD)).expect("a record");
        let (key, _) = record.match_indices("k down").nth(40).expect("many keys");
        let rest = record[key..].split_once('\n').expect("a line").1;
        let other = format!("{}{rest}", &record[..key]);
        fs::write(folder.join(files::RECORD), other).expect("the record");
        assert!(replay(&folder, &[]).is_err(), "a lost key changes the play");
        fs::remove_dir_all(folder).expect("the folder of the test");
    }

    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_pilot_wins_a_world_of_yoda_stories() {
        let folder = won(GameKind::Yoda, 3020);
        replay(&folder, &[]).expect("the same play");
        fs::remove_dir_all(folder).expect("the folder of the test");
    }

    /// The folder of a play that the pilot won.
    fn won(game: GameKind, seed: i32) -> PathBuf {
        let name = format!("da-playtest-play-{game:?}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).expect("a folder");
        let plan = Plan::of_seed(game, seed, Speed::Fast);
        fs::write(folder.join(files::PLAN), plan.to_text()).expect("a plan");
        play(&folder).expect("a play");
        let text = fs::read_to_string(folder.join(files::RESULT)).expect("a result");
        let result = PlayResult::from_text(&text).expect("a good result");
        assert_eq!(result.issues, []);
        assert_eq!(result.ending, Ending::Won, "{result:?}");
        folder
    }
}
