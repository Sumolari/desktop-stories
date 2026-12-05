//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;
use std::process;

use da_engine::{Buttons, Command, Scene};
use da_formats::GameData;
use da_media::VideoWriter;
use da_render::RgbImage;
use da_script::InputScript;

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// One step up from the start cell of zone 251 goes through a door into zone 275. The key
/// pressed in tick 7, when the entry checks end, starts the walk only with its repeat in
/// tick 8 (as in `da-script`'s door test).
const THROUGH_A_DOOR: &str = "seed 1
zone 251
6 -
2 up
5 -
";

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

/// The differences of `got` to `own` and to `other`, only on the bytes where `own` and
/// `other` differ. The two drawn frames of two ticks can differ in a small part only
/// (for example the tick number), and on the whole frame the loss of the encoder is
/// larger than that part.
fn differences_where_frames_differ(got: &[u8], own: &[u8], other: &[u8]) -> (u64, u64) {
    got.iter()
        .zip(own.iter().zip(other))
        .filter(|(_, (own, other))| own != other)
        .fold((0, 0), |(to_own, to_other), (got, (own, other))| {
            (
                to_own + u64::from(got.abs_diff(*own)),
                to_other + u64::from(got.abs_diff(*other)),
            )
        })
}

/// Encodes the door walk and decodes it with `ffmpeg`. Each decoded frame must be close to
/// the frame drawn for its tick. Its status bar must be nearer to the status bar of its
/// tick than to those of the ticks before and after, on the pixels where they differ: the
/// tick number is different in each frame, and in sharp text the encoder keeps it.
#[test]
#[ignore = "needs the original game files in binary/ and ffmpeg"]
fn video_shows_every_tick() {
    let game = load();
    let script = InputScript::parse(THROUGH_A_DOOR).unwrap();
    let start = script.start(&game).unwrap();
    let ticks = start.run(&game, script.commands());
    let path = std::env::temp_dir().join(format!("da-media-test-{}.mp4", std::process::id()));
    let drawn: Vec<RgbImage> = std::iter::once((&start, Command::Tick(Buttons::NONE)))
        .chain(ticks.iter().map(|tick| (&tick.state, tick.command)))
        .map(|(state, command)| {
            da_render::frame_with_status(&game, &Scene::new(&game, state), command).unwrap()
        })
        .collect();
    let mut video =
        VideoWriter::create(&path, drawn[0].width, drawn[0].height, start.tick_length()).unwrap();
    for frame in &drawn {
        video.push(frame).unwrap();
    }
    video.finish().unwrap();

    let probe = process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=codec_name,width,height"])
        .args(["-of", "csv=p=0"])
        .arg(&path)
        .output()
        .unwrap();
    let height = da_render::STATUS_FRAME_WIDTH + da_render::BAR_HEIGHT;
    assert_eq!(
        String::from_utf8_lossy(&probe.stdout).trim(),
        format!("av1,{},{height}", da_render::STATUS_FRAME_WIDTH)
    );

    let decoded = process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    let frame_len = da_render::STATUS_FRAME_WIDTH * height * 3;
    let frames: Vec<&[u8]> = decoded.stdout.chunks(frame_len).collect();
    assert_eq!(
        frames.len(),
        ticks.len() + 1,
        "one frame for the start and each tick"
    );

    let drawn: Vec<Vec<u8>> = drawn.into_iter().map(|frame| frame.pixels).collect();
    let mut worst: f64 = 0.0;
    // The status bar below the zone shows the tick number in sharp text.
    let bar = da_render::STATUS_FRAME_WIDTH * da_render::STATUS_FRAME_WIDTH * 3;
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
                let (to_own, to_other) = differences_where_frames_differ(
                    &got[bar..],
                    &drawn[index][bar..],
                    &other[bar..],
                );
                assert!(
                    to_own < to_other,
                    "frame {index} is nearer to the frame of tick {neighbour}"
                );
            }
        }
    }
    println!("largest mean difference: {worst:.2}");
}
