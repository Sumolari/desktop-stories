//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use std::process::Command;

use da_engine::{Buttons, Event, InputScript, Position};
use da_formats::GameData;

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// Zone 251 has no placed characters, and one step up from the start cell goes through a
/// door into zone 275. In zones with enemies, the enemies stand still in the engine, so
/// they can block a door that the original opens when they move. The first 6 ticks are
/// the entry checks of the start zone.
const THROUGH_A_DOOR: &str = "seed 1
zone 251
6 -
1 up
6 -
";

#[test]
#[ignore = "needs the original game files in binary/"]
fn scripted_walk_goes_through_a_door() {
    let game = load();
    let script = InputScript::parse(THROUGH_A_DOOR).unwrap();
    let start = script.start(&game).unwrap();
    assert_eq!(start.world.hero.position, Position { x: 8, y: 8 });

    let ticks = start.run(&game, script.commands());
    let entered: Vec<(u64, Event)> = ticks
        .iter()
        .flat_map(|tick| {
            tick.events
                .iter()
                .map(|event| (tick.state.tick, event.clone()))
        })
        .filter(|(_, event)| matches!(event, Event::ChangedZone { .. }))
        .collect();
    assert_eq!(entered, [(7, Event::ChangedZone { from: 251, to: 275 })]);
    let last = &ticks.last().unwrap().state;
    assert_eq!(
        (last.world.zone, last.world.hero.position),
        (275, Position { x: 4, y: 8 })
    );
}

/// Mean difference of one colour channel between a decoded frame and the drawn frame.
/// AV1 with 4:2:0 colour is not lossless, so the frames are close but not equal; the
/// largest mean seen for this walk was 4.32. This limit finds frames that are very
/// wrong; `video_shows_every_tick` finds frames that are in the wrong place.
const MAX_MEAN_DIFFERENCE: f64 = 6.0;

fn difference(a: &[u8], b: &[u8]) -> u64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum()
}

/// Encodes the door walk and decodes it with `ffmpeg`. Each decoded frame must be close to
/// the frame drawn for its tick, and nearer to it than to the frames of the ticks before
/// and after (the tick number in the status bar is different in each frame).
#[test]
#[ignore = "needs the original game files in binary/ and ffmpeg"]
fn video_shows_every_tick() {
    let game = load();
    let script = InputScript::parse(THROUGH_A_DOOR).unwrap();
    let start = script.start(&game).unwrap();
    let ticks = start.run(&game, script.commands());
    let path = std::env::temp_dir().join(format!("da-replay-test-{}.mp4", std::process::id()));
    da_replay::write_video(&game, &start, &ticks, &path).unwrap();

    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=codec_name,width,height"])
        .args(["-of", "csv=p=0"])
        .arg(&path)
        .output()
        .unwrap();
    let height = da_replay::CANVAS_SIZE + da_replay::BAR_HEIGHT;
    assert_eq!(
        String::from_utf8_lossy(&probe.stdout).trim(),
        format!("av1,{},{height}", da_replay::CANVAS_SIZE)
    );

    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    let frame_len = da_replay::CANVAS_SIZE * height * 3;
    let frames: Vec<&[u8]> = decoded.stdout.chunks(frame_len).collect();
    assert_eq!(
        frames.len(),
        ticks.len() + 1,
        "one frame for the start and each tick"
    );

    let drawn: Vec<Vec<u8>> = std::iter::once(da_replay::video_frame(&game, &start, Buttons::NONE))
        .chain(ticks.iter().map(|tick| match tick.command {
            da_engine::Command::Tick(buttons) => {
                da_replay::video_frame(&game, &tick.state, buttons)
            }
            da_engine::Command::DropItemOnHero { .. } => unreachable!("no drops"),
        }))
        .map(|frame| frame.unwrap().pixels)
        .collect();
    let mut worst: f64 = 0.0;
    for (index, got) in frames.iter().enumerate() {
        let own = difference(got, &drawn[index]);
        #[expect(clippy::cast_precision_loss, reason = "a mean for a test limit")]
        let mean = own as f64 / frame_len as f64;
        worst = worst.max(mean);
        assert!(
            mean < MAX_MEAN_DIFFERENCE,
            "frame {index} differs by {mean:.2}"
        );
        for neighbour in [index.checked_sub(1), Some(index + 1)]
            .into_iter()
            .flatten()
        {
            if let Some(other) = drawn.get(neighbour) {
                assert!(
                    own < difference(got, other),
                    "frame {index} is nearer to the frame of tick {neighbour}"
                );
            }
        }
    }
    println!("largest mean difference: {worst:.2}");
}
