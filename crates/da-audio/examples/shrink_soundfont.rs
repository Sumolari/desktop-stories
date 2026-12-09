//! Makes the bundled SoundFont: `cargo run --release -p da-audio --example shrink_soundfont
//! -- FluidR3Mono_GM2-315.SF2 crates/da-audio/banks/fluidr3mono-gm-22050.sf2`.
//! See `crates/da-audio/banks/README.md`.

use std::process::ExitCode;

const RATE: u32 = 22_050;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = args.as_slice() else {
        eprintln!("usage: shrink_soundfont <input.sf2> <output.sf2>");
        return ExitCode::FAILURE;
    };
    let result = std::fs::read(input)
        .map_err(|error| format!("{input}: {error}"))
        .and_then(|bytes| {
            da_audio::soundfont::resample_sf2(&bytes, RATE).map_err(|error| error.to_string())
        })
        .and_then(|bytes| {
            da_audio::soundfont::load(&bytes).map_err(|error| error.to_string())?;
            std::fs::write(output, &bytes).map_err(|error| format!("{output}: {error}"))?;
            Ok(bytes.len())
        });
    match result {
        Ok(size) => {
            println!("{output}: {size} bytes");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("shrink_soundfont: {error}");
            ExitCode::FAILURE
        }
    }
}
