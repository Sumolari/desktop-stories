//! Makes the bundled SoundFont: `cargo run --release -p da-audio --example shrink_soundfont
//! -- FluidR3Mono_GM2-315.SF2 crates/da-audio/banks/fluidr3mono-gm-22050.sf2pack`.
//! It resamples the SoundFont, then packs it. See `crates/da-audio/banks/README.md`.

use std::process::ExitCode;

use da_audio::{sf2_pack, soundfont};

const RATE: u32 = 22_050;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = args.as_slice() else {
        eprintln!("usage: shrink_soundfont <input.sf2> <output.sf2pack>");
        return ExitCode::FAILURE;
    };
    let result = std::fs::read(input)
        .map_err(|error| format!("{input}: {error}"))
        .and_then(|bytes| shrink(&bytes).map_err(|error| error.to_string()))
        .and_then(|(sf2_size, packed)| {
            std::fs::write(output, &packed).map_err(|error| format!("{output}: {error}"))?;
            Ok((sf2_size, packed.len()))
        });
    match result {
        Ok((sf2_size, size)) => {
            println!("{output}: {size} bytes (SoundFont of {sf2_size} bytes)");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("shrink_soundfont: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The size of the resampled SoundFont, and its packed form, after a check that the packed
/// form gives the same bytes and that `rustysynth` reads them.
fn shrink(bytes: &[u8]) -> Result<(usize, Vec<u8>), da_audio::Error> {
    let sf2 = soundfont::resample_sf2(bytes, RATE)?;
    let packed = sf2_pack::pack(&sf2)?;
    if sf2_pack::unpack(&packed)? != sf2 {
        return Err(da_audio::Error::Unsupported(
            "the packed SoundFont does not give the same bytes".to_owned(),
        ));
    }
    soundfont::load(&packed)?;
    Ok((sf2.len(), packed))
}
