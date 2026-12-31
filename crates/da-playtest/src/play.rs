//! One play without a window, in this process.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use da_engine::GameState;
use da_formats::language::TextLanguage;
use da_formats::{GameData, GameKind};
use da_frontend::Play;
use da_pilot::{Pilot, Plan, files};
use da_player::Player;
use da_test_data::Edition;
use da_ui_host::UiHost;
use da_ui_model::layout::Viewport;
use da_ui_model::ui::Platform;

/// The size of the window of the Mac app.
const SIZE: (f64, f64, f64) = (1100.0, 804.0, 2.0);

fn clock() -> f64 {
    0.0
}

/// The game in a language, or in Spanish when the plan has no language.
fn game(kind: GameKind, language: Option<TextLanguage>) -> Result<Play, String> {
    let (spanish, all) = match kind {
        GameKind::Indy => (da_test_data::INDY_SPANISH, &da_test_data::INDY[..]),
        GameKind::Yoda => (da_test_data::YODA_SPANISH, &da_test_data::YODA[..]),
    };
    let Some(language) = language else {
        return game_of(spanish);
    };
    for edition in all {
        if let Ok(play) = game_of(*edition)
            && play.game().language == Some(language)
        {
            return Ok(play);
        }
    }
    Err(format!("no game files in {language:?}"))
}

fn game_of_files(data: &[u8], program: &[u8]) -> Result<Play, String> {
    let data =
        GameData::from_bytes(data, program).map_err(|error| format!("the game files: {error}"))?;
    let mut play = Play::new(data, 0);
    play.load_profile("");
    Ok(play)
}

fn game_of(edition: Edition) -> Result<Play, String> {
    let read = |name: &str| edition.try_read(name).map_err(|error| error.to_string());
    let mut play = game_of_files(&read(edition.data)?, &read(edition.program)?)?;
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
    let plan = Plan::from_text(&read(folder, files::PLAN)?)?;
    play_in(folder, &mut game(plan.game, plan.language)?)
}

fn read(folder: &Path, name: &str) -> Result<String, String> {
    fs::read_to_string(folder.join(name)).map_err(|error| format!("{name}: {error}"))
}

fn play_in(folder: &Path, play: &mut Play) -> Result<(), String> {
    let wrong = |error: std::io::Error| format!("{}: {error}", folder.display());
    let mut host = ui();
    let start = Instant::now();
    let mut pilot = Pilot::start(folder, play, Duration::ZERO).map_err(wrong)?;
    while !pilot.done() {
        pilot
            .frame(&mut host, play, start.elapsed())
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
    let plan = Plan::from_text(&read(folder, files::PLAN)?)?;
    replay_in(folder, zones, &mut game(plan.game, plan.language)?)
}

fn replay_in(folder: &Path, zones: &[&str], game: &mut Play) -> Result<(), String> {
    let plan = Plan::from_text(&read(folder, files::PLAN)?)?;
    let found = da_pilot::replay(&plan, &read(folder, files::RECORD)?, &mut ui(), game);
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

    use da_pilot::{Demo, DemoOptions, Ending, LiveReplay, PlayResult, Speed};
    use da_test_files::{indy, yoda};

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

    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn a_demo_with_few_ticks_starts_the_next_game_soon() {
        let name = format!("da-playtest-demo-ticks-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        for (edition, game_kind) in [
            (da_test_data::INDY_ENGLISH, GameKind::Indy),
            (da_test_data::YODA_ENGLISH, GameKind::Yoda),
        ] {
            let folder = folder.join(format!("{game_kind:?}"));
            let options = DemoOptions {
                ticks: Some(200),
                ..DemoOptions::default()
            };
            let mut host = ui();
            let mut game = game_of(edition).expect("the game");
            let games = vec![game_kind];
            let mut now = Duration::ZERO;
            let mut demo =
                Demo::start_exact(&mut game, games, Some(&folder), options, now).expect("a demo");
            // Two games of 200 ticks of 0.14 s, with time to read, and a part of the third.
            for _ in 0..60 * 240 {
                now += Duration::from_nanos(16_666_667);
                demo.frame(&mut host, &mut game, now);
            }
            drop(demo);
            let mut folders: Vec<_> = fs::read_dir(&folder)
                .expect("the records")
                .map(|entry| entry.expect("a record").path())
                .collect();
            folders.sort();
            assert!(folders.len() > 2, "{folders:?}");
            for folder in &folders[..2] {
                let result = fs::read_to_string(folder.join(files::RESULT)).expect("a result");
                let result = PlayResult::from_text(&result).expect("a good result");
                assert_eq!((result.ending, result.ticks), (Ending::Limit, 200));
                replay(folder, &[]).expect("the same play");
            }
        }
        fs::remove_dir_all(folder).expect("the folder of the test");
    }

    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn a_demo_of_one_seed_plays_its_world_again_and_each_record_gives_the_same_play() {
        let name = format!("da-playtest-demo-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let frame = Duration::from_nanos(16_666_667);
        let mut host = ui();
        let mut game = game_of(da_test_data::INDY_ENGLISH).expect("the game");
        let games = vec![GameKind::Indy];
        let mut now = Duration::from_secs(7);
        let options = DemoOptions {
            seed: Some(3),
            ..DemoOptions::default()
        };
        let mut demo =
            Demo::start_exact(&mut game, games, Some(&folder), options, now).expect("a demo");
        let folders = || {
            let mut folders: Vec<_> = fs::read_dir(&folder)
                .expect("the records")
                .map(|entry| entry.expect("a record").path())
                .collect();
            folders.sort();
            folders
        };
        while folders().len() < 2 {
            for _ in 0..600 {
                now += frame;
                demo.frame(&mut host, &mut game, now);
            }
        }
        for _ in 0..20_000 {
            now += frame;
            demo.frame(&mut host, &mut game, now);
        }
        assert_eq!(host.ui().screens(), [], "the end screen closed");
        drop(demo);

        let folders = folders();
        let result = fs::read_to_string(folders[0].join(files::RESULT)).expect("a result");
        let result = PlayResult::from_text(&result).expect("a good result");
        assert_eq!(result.ending, Ending::Won, "{result:?}");
        let [first, second] =
            [0, 1].map(|at| fs::read_to_string(folders[at].join(files::PLAN)).expect("a plan"));
        assert_eq!(first, second);
        replay(&folders[1], &[]).expect("the same second play");

        // Another platform, window and frame rate.
        let mut host = UiHost::new(Platform::Linux, clock, false);
        host.set_viewport(Viewport::new(1500.0, 1000.0, 1.0));
        let mut game = game_of(da_test_data::INDY_ENGLISH).expect("the game");
        let mut now = Duration::ZERO;
        let mut live = LiveReplay::start(&folders[0], &mut game, now).expect("a replay");
        while !live.done() {
            now += Duration::from_millis(41);
            live.frame(&mut host, &mut game, now);
        }
        let found = live.found();
        assert_eq!(found.different_at, None);
        assert!(found.same_until + 20 > result.ticks, "{found:?}");
        fs::remove_dir_all(folder).expect("the folder of the test");
    }

    #[test]
    fn the_pilot_wins_made_up_worlds_and_the_records_give_the_same_plays() {
        let indy = [indy::data_file(), indy::program_file()];
        let yoda = [yoda::data_file(), yoda::program_file()];
        std::thread::scope(|scope| {
            for (kind, files) in [(GameKind::Indy, &indy), (GameKind::Yoda, &yoda)] {
                for seed in 1..=8 {
                    scope.spawn(move || {
                        let game = || game_of_files(&files[0], &files[1]).expect("the game");
                        let name = format!("made-up-{kind:?}-{seed}");
                        let folder = won_in(&name, kind, seed, |at| play_in(at, &mut game()));
                        replay_in(&folder, &[], &mut game()).expect("the same play");
                        fs::remove_dir_all(folder).expect("the folder of the test");
                    });
                }
            }
        });
    }

    /// The folder of a play that the pilot won.
    fn won(game: GameKind, seed: i32) -> PathBuf {
        won_in(&format!("play-{game:?}"), game, seed, play)
    }

    fn won_in(
        name: &str,
        game: GameKind,
        seed: i32,
        play_in: impl FnOnce(&Path) -> Result<(), String>,
    ) -> PathBuf {
        let name = format!("da-playtest-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).expect("a folder");
        let plan = Plan::of_seed(game, seed, Speed::Fast);
        fs::write(folder.join(files::PLAN), plan.to_text()).expect("a plan");
        play_in(&folder).expect("a play");
        let text = fs::read_to_string(folder.join(files::RESULT)).expect("a result");
        let result = PlayResult::from_text(&text).expect("a good result");
        println!("{}", result.to_text());
        assert_eq!(result.issues, [], "{}", folder.display());
        assert_eq!(
            result.ending,
            Ending::Won,
            "{} {result:?}",
            folder.display()
        );
        folder
    }
}
