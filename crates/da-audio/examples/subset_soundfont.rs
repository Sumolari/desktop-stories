//! Makes the bundled SoundFont for the music of the game: `cargo run --release -p da-audio
//! --example subset_soundfont -- <SoundFont> <output.sf2pack> <MIDI files>…`. It keeps
//! only what the MIDI files play (`da_audio::sf2_subset`), packs the result, and checks
//! that each MIDI file gives the same samples as with the whole SoundFont. The SoundFont
//! and the MIDI files can be packed (`.sf2pack`, SZDD). See `crates/da-audio/banks/README.md`.

use std::process::ExitCode;
use std::sync::Arc;

use da_audio::{Error, sf2_pack, sf2_subset, soundfont};

const RATE: u32 = 22_050;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, midi_files @ ..] = args.as_slice() else {
        eprintln!("usage: subset_soundfont <SoundFont> <output.sf2pack> <MIDI files>…");
        return ExitCode::FAILURE;
    };
    match run(input, output, midi_files) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("subset_soundfont: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(input: &str, output: &str, midi_files: &[String]) -> Result<(), String> {
    let read = |path: &str| std::fs::read(path).map_err(|error| format!("{path}: {error}"));
    let whole = read(input)?;
    let whole = if sf2_pack::is_packed(&whole) {
        sf2_pack::unpack(&whole).map_err(|error| error.to_string())?
    } else {
        whole
    };
    let midi: Vec<(&String, Vec<u8>)> = midi_files
        .iter()
        .map(|path| {
            let bytes = read(path)?;
            let bytes = da_formats::szdd::expand_if_packed(&bytes)
                .map_err(|error| format!("{path}: {error}"))?
                .into_owned();
            Ok((path, bytes))
        })
        .collect::<Result<_, String>>()?;
    let files: Vec<&[u8]> = midi.iter().map(|(_, bytes)| bytes.as_slice()).collect();
    let needs = sf2_subset::needs(&files).map_err(|error| error.to_string())?;
    println!(
        "programs {:?}, drum keys {:?}",
        needs.programs, needs.drum_keys
    );
    let sf2 = sf2_subset::subset(&whole, &needs).map_err(|error| error.to_string())?;
    let packed = check(&sf2, &whole, &midi).map_err(|error| error.to_string())?;
    std::fs::write(output, &packed).map_err(|error| format!("{output}: {error}"))?;
    println!(
        "{output}: {} bytes (SoundFont of {} bytes; the whole SoundFont has {} bytes)",
        packed.len(),
        sf2.len(),
        whole.len()
    );
    Ok(())
}

/// The packed form of `sf2`, after a check that it gives the same bytes, and that each MIDI
/// file gives the same samples with `sf2` as with `whole`.
fn check(sf2: &[u8], whole: &[u8], midi: &[(&String, Vec<u8>)]) -> Result<Vec<u8>, Error> {
    let packed = sf2_pack::pack(sf2)?;
    if sf2_pack::unpack(&packed)? != sf2 {
        return Err(Error::Unsupported(
            "the packed SoundFont does not give the same bytes".to_owned(),
        ));
    }
    let small = soundfont::load(&packed)?;
    let large: Arc<soundfont::SoundFont> = soundfont::load(whole)?;
    for (path, bytes) in midi {
        let expected = soundfont::render(bytes, RATE, &large)?;
        let got = soundfont::render(bytes, RATE, &small)?;
        if got.samples != expected.samples {
            return Err(Error::Unsupported(format!(
                "{path} does not give the same samples with the subset"
            )));
        }
        println!("{path}: same {} samples", got.samples.len());
    }
    Ok(packed)
}
