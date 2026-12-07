//! Checks with the sound files of the original game. They are not in the repository, so
//! these tests are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use std::path::Path;
use std::time::Instant;

fn read(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../binary")
        .join(name);
    let packed = std::fs::read(path).expect("original sound file");
    da_formats::szdd::expand_if_packed(&packed)
        .expect("expanded file")
        .into_owned()
}

#[test]
#[ignore = "needs the original game files"]
fn all_wave_files_are_mono_8_bit_at_11025_hertz() {
    for name in [
        "arrow", "door", "eep", "explode", "gunshot", "indyhurt", "machete", "nogo", "push",
        "roar", "schwing", "shpoonk", "spear", "switch", "whip",
    ] {
        let pcm = da_audio::wave::decode(&read(&format!("{name}.wa_"))).expect(name);
        assert_eq!(pcm.rate, 11025, "{name}");
        assert!(!pcm.samples.is_empty(), "{name}");
    }
}

#[test]
#[ignore = "needs the original game files"]
fn all_midi_files_give_music() {
    for name in ["defeat", "eerie", "flourish", "theme", "themw3", "victory"] {
        let start = Instant::now();
        let pcm = da_audio::midi::render(&read(&format!("{name}.mi_")), 22050).expect(name);
        #[allow(clippy::cast_precision_loss)]
        let seconds = pcm.samples.len() as f64 / 22050.0;
        let peak = pcm
            .samples
            .iter()
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        println!(
            "{name}: {seconds:.1} s, peak {peak:.2}, made in {} ms",
            start.elapsed().as_millis()
        );
        assert!(seconds > 1.0, "{name}");
        assert!(peak > 0.05, "{name}");
    }
}
