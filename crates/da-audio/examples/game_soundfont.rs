//! Makes the bundled SoundFont from FluidR3Mono GM. `tools/audio/sound-font.sh` downloads the
//! source and starts this program; `crates/da-audio/banks/README.md` tells what each step does.

use std::collections::BTreeSet;
use std::error::Error;
use std::process::ExitCode;

use da_audio::{sf2_pack, sf2_subset, soundfont};

const USAGE: &str = "usage: game_soundfont --source <SoundFont> --output <sf2pack> \
    --programs <8,43,…> --drum-keys <40,49,…> [MIDI files to compare…]";
const RATE: u32 = 22_050;

#[derive(Default)]
struct Options {
    source: String,
    output: String,
    needs: sf2_subset::Needs,
    midi_files: Vec<String>,
}

fn main() -> ExitCode {
    match options(std::env::args().skip(1))
        .map_err(Into::into)
        .and_then(|options| run(&options))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("game_soundfont: {error}");
            ExitCode::FAILURE
        }
    }
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| USAGE.to_owned());
        match arg.as_str() {
            "--source" => options.source = value()?,
            "--output" => options.output = value()?,
            "--programs" => options.needs.programs = numbers(&value()?)?,
            "--drum-keys" => options.needs.drum_keys = numbers(&value()?)?,
            flag if flag.starts_with("--") => return Err(USAGE.to_owned()),
            _ => options.midi_files.push(arg),
        }
    }
    if options.source.is_empty() || options.output.is_empty() || options.needs.programs.is_empty() {
        return Err(USAGE.to_owned());
    }
    Ok(options)
}

fn numbers(list: &str) -> Result<BTreeSet<u8>, String> {
    list.split(',')
        .map(|number| {
            number
                .parse()
                .map_err(|error| format!("{number:?}: {error}"))
        })
        .collect()
}

fn run(options: &Options) -> Result<(), Box<dyn Error>> {
    let whole = soundfont::resample_sf2(&read(&options.source)?, RATE)?;
    let game = sf2_subset::subset(&whole, &options.needs)?;
    let packed = sf2_pack::pack(&game)?;
    if sf2_pack::unpack(&packed)? != game {
        return Err("the packed SoundFont does not give the same bytes".into());
    }
    compare_music(options, &whole, &packed)?;
    std::fs::write(&options.output, &packed)
        .map_err(|error| format!("{}: {error}", options.output))?;
    println!(
        "{}: {} bytes (unpacked: {} bytes)",
        options.output,
        packed.len(),
        game.len()
    );
    Ok(())
}

/// Checks that the MIDI files play exactly the programs and drum keys of the options, and that
/// they give the same samples with `packed` as with `whole`.
fn compare_music(options: &Options, whole: &[u8], packed: &[u8]) -> Result<(), Box<dyn Error>> {
    let small = soundfont::load(packed)?;
    if options.midi_files.is_empty() {
        return Ok(());
    }
    let large = soundfont::load(whole)?;
    let music = options
        .midi_files
        .iter()
        .map(|path| {
            da_formats::szdd::expand_if_packed(&read(path)?)
                .map(std::borrow::Cow::into_owned)
                .map_err(|error| format!("{path}: {error}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let files: Vec<&[u8]> = music.iter().map(Vec::as_slice).collect();
    let played = sf2_subset::needs(&files)?;
    if played != options.needs {
        return Err(format!("the MIDI files play {played:?}").into());
    }
    for (path, bytes) in options.midi_files.iter().zip(files) {
        let expected = soundfont::render(bytes, RATE, &large)?;
        let got = soundfont::render(bytes, RATE, &small)?;
        if got.samples != expected.samples {
            return Err(format!("{path} does not give the same samples").into());
        }
        println!("{path}: same {} samples", got.samples.len());
    }
    Ok(())
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}
