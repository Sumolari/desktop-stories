//! Checks with the sound files of the original game. They are not in the repository, so
//! these tests are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use std::path::Path;
use std::time::Instant;

/// The bank of the Freedoom project (`banks/README.md`), to compare with the banks of the
/// original. Only the tests have it: the programs do not contain it.
fn freedoom() -> da_audio::fm::Bank {
    da_audio::fm::Bank::from_genmidi(include_bytes!("../banks/freedoom-genmidi.op2"))
        .expect("Freedoom bank")
}

/// A synthesizer name and a function that renders the file with it.
type Render<'a> = (&'a str, Box<dyn Fn() -> da_audio::Pcm + 'a>);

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
    use da_audio::fm;
    use da_audio::midi::{self, Arrangement};

    let bank = freedoom();
    let sound_font =
        da_audio::soundfont::load(da_audio::soundfont::FLUID_PACKED).expect("SoundFont");
    for name in ["defeat", "eerie", "flourish", "theme", "themw3", "victory"] {
        let bytes = read(&format!("{name}.mi_"));
        let renders: [Render; 4] = [
            (
                "simple, extended",
                Box::new(|| midi::render(&bytes, 22050, Arrangement::Extended).expect(name)),
            ),
            (
                "simple, base",
                Box::new(|| midi::render(&bytes, 22050, Arrangement::Base).expect(name)),
            ),
            (
                "OPL2 Freedoom, base",
                Box::new(|| {
                    fm::render(&bytes, 22050, &bank, Arrangement::Base, fm::Driver::AdLib)
                        .expect(name)
                }),
            ),
            (
                "SoundFont FluidR3Mono",
                Box::new(|| da_audio::soundfont::render(&bytes, 22050, &sound_font).expect(name)),
            ),
        ];
        for (synthesizer, render) in renders {
            let start = Instant::now();
            let pcm = render();
            #[allow(clippy::cast_precision_loss)]
            let seconds = pcm.samples.len() as f64 / 22050.0;
            let peak = pcm
                .samples
                .iter()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
            println!(
                "{name} ({synthesizer}): {seconds:.1} s, peak {peak:.2}, made in {} ms",
                start.elapsed().as_millis()
            );
            assert!(seconds > 1.0, "{name}");
            assert!(peak > 0.05, "{name}");
        }
    }
}

/// Writes the theme and the world start sound, made with the bank of the Windows 3.1 Ad
/// Lib driver, as WAV files, to compare them with a recording of the original. The driver
/// is Microsoft data and is not in the repository: give its path in `DA_MSADLIB`, and a
/// folder for the WAV files in `DA_RENDER_DIR`.
#[test]
#[ignore = "needs the original game files and MSADLIB.DRV"]
fn the_ad_lib_driver_bank_renders_the_theme() {
    use da_audio::fm::{self, Bank};
    use da_audio::midi::Arrangement;
    use da_formats::ne::{self, Id};

    let (Ok(driver), Ok(folder)) = (std::env::var("DA_MSADLIB"), std::env::var("DA_RENDER_DIR"))
    else {
        println!("DA_MSADLIB or DA_RENDER_DIR is not set");
        return;
    };
    let driver = std::fs::read(driver).expect("MSADLIB.DRV");
    let resources = ne::resources(&driver).expect("NE resources");
    let resource = |kind: u16| {
        resources
            .iter()
            .find(|resource| resource.kind == Id::Number(kind) && resource.id == Id::Number(1))
            .expect("bank resource")
            .data
    };
    let bank = Bank::from_adlib(resource(256), resource(257))
        .and_then(|bank| bank.with_adlib_transpose(&driver))
        .expect("bank");
    let freedoom = freedoom();
    for name in ["flourish", "themw3"] {
        for (label, bank, driver) in [
            ("adlib", &bank, fm::Driver::AdLib),
            ("adlib-generic", &bank, fm::Driver::Generic),
            ("freedoom", &freedoom, fm::Driver::AdLib),
            ("freedoom-generic", &freedoom, fm::Driver::Generic),
        ] {
            let pcm = fm::render(
                &read(&format!("{name}.mi_")),
                44100,
                bank,
                Arrangement::Base,
                driver,
            )
            .expect(name);
            write_wav(
                &Path::new(&folder).join(format!("{name}-{label}.wav")),
                &pcm,
            );
        }
    }
}

/// Writes the theme made as on Windows 95 (all channels, with the bank and rules of the
/// Sound Blaster 16 driver), and with the generic rules, each arrangement alone and the
/// Freedoom bank, to compare them with a recording of the original. The driver is Creative
/// data and is not in the repository: give the path of `SB16.VXD` in `DA_SB16_VXD`, and a
/// folder for the WAV files in `DA_RENDER_DIR`.
#[test]
#[ignore = "needs the original game files and SB16.VXD"]
fn the_sound_blaster_16_bank_renders_the_theme() {
    use da_audio::fm::{self, Bank};
    use da_audio::midi::Arrangement;

    let (Ok(driver), Ok(folder)) = (std::env::var("DA_SB16_VXD"), std::env::var("DA_RENDER_DIR"))
    else {
        println!("DA_SB16_VXD or DA_RENDER_DIR is not set");
        return;
    };
    let bank = Bank::from_sb16_vxd(&std::fs::read(driver).expect("SB16.VXD")).expect("bank");
    let freedoom = freedoom();
    for (label, bank, arrangement, driver) in [
        ("all", &bank, Arrangement::All, fm::Driver::Sb16),
        ("all-generic", &bank, Arrangement::All, fm::Driver::Generic),
        ("base", &bank, Arrangement::Base, fm::Driver::Sb16),
        ("extended", &bank, Arrangement::Extended, fm::Driver::Sb16),
        ("freedoom", &freedoom, Arrangement::All, fm::Driver::Sb16),
    ] {
        let pcm = fm::render(&read("theme.mi_"), 44100, bank, arrangement, driver).expect("theme");
        write_wav(
            &Path::new(&folder).join(format!("theme-sb16-{label}.wav")),
            &pcm,
        );
    }
}

/// Writes mono 16-bit samples as a WAV file.
fn write_wav(path: &Path, pcm: &da_audio::Pcm) {
    let data_len = u32::try_from(pcm.samples.len() * 2).unwrap();
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data_len).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(pcm.rate.to_le_bytes());
    wav.extend((pcm.rate * 2).to_le_bytes());
    wav.extend(2_u16.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(data_len.to_le_bytes());
    for sample in &pcm.samples {
        #[allow(clippy::cast_possible_truncation)]
        wav.extend(((sample * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, wav).expect("WAV file");
    println!("{}", path.display());
}

/// Writes the theme made with the bundled SoundFont and, when `DA_FULL_SF2` gives the
/// path of the SoundFont before [`da_audio::soundfont::resample_sf2`], with that one too,
/// as WAV files in `DA_RENDER_DIR`, to hear and compare them.
#[test]
#[ignore = "needs the original game files"]
fn the_bundled_soundfont_renders_the_theme() {
    use da_audio::soundfont;

    let Ok(folder) = std::env::var("DA_RENDER_DIR") else {
        println!("DA_RENDER_DIR is not set");
        return;
    };
    let theme = read("theme.mi_");
    let bundled = soundfont::load(soundfont::FLUID_PACKED).expect("bundled SoundFont");
    let pcm = soundfont::render(&theme, 22050, &bundled).expect("theme");
    write_wav(&Path::new(&folder).join("theme-sf-22050.wav"), &pcm);
    if let Ok(full) = std::env::var("DA_FULL_SF2") {
        let full = soundfont::load(&std::fs::read(full).expect("SoundFont")).expect("SoundFont");
        let pcm = soundfont::render(&theme, 22050, &full).expect("theme");
        write_wav(&Path::new(&folder).join("theme-sf-full.wav"), &pcm);
    }
}

/// The mixer asks a track for parts of each size: they give the same samples as one render.
#[test]
#[ignore = "needs the original game files"]
fn small_parts_give_the_same_samples_as_one_render() {
    use da_audio::fm::{self, Driver};
    use da_audio::midi::{self, Arrangement};
    use std::sync::Arc;
    let pack = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("banks")
            .join(da_audio::soundfont::FLUID_FILE_NAME),
    )
    .unwrap();
    let sf = da_audio::soundfont::load(&pack).unwrap();
    let bank = Arc::new(freedoom());
    for name in ["flourish", "eerie"] {
        let bytes = read(&format!("{name}.mi_"));
        let sources = || -> Vec<Box<dyn da_audio::Source>> {
            vec![
                fm::source(
                    &bytes,
                    22050,
                    Arc::clone(&bank),
                    Arrangement::Base,
                    Driver::AdLib,
                )
                .unwrap(),
                fm::source(
                    &bytes,
                    22050,
                    Arc::clone(&bank),
                    Arrangement::All,
                    Driver::Sb16,
                )
                .unwrap(),
                midi::source(&bytes, 22050, Arrangement::Extended).unwrap(),
                da_audio::soundfont::source(&bytes, 22050, &sf).unwrap(),
            ]
        };
        for (mut whole, mut parts) in sources().into_iter().zip(sources()) {
            let mut a = Vec::new();
            while whole.render(&mut a, 1 << 20) {}
            let mut b = Vec::new();
            let sizes = [1, 37, 735, 4096, 2, 1500];
            let mut i = 0;
            while parts.render(&mut b, sizes[i % sizes.len()]) {
                i += 1;
            }
            assert_eq!(a.len(), b.len(), "{name}");
            assert!(
                a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()),
                "{name}"
            );
        }
    }
}

/// The bundled SoundFont has all that the music of the game plays, and nothing more: it is
/// its own subset for the six MIDI files.
#[test]
#[ignore = "needs the original game files"]
fn the_bundled_soundfont_is_the_subset_for_the_music_of_the_game() {
    use da_audio::{sf2_pack, sf2_subset, soundfont};

    let files: Vec<Vec<u8>> = ["defeat", "eerie", "flourish", "theme", "themw3", "victory"]
        .iter()
        .map(|name| read(&format!("{name}.mi_")))
        .collect();
    let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let needs = sf2_subset::needs(&files).expect("MIDI files");
    let bundled = sf2_pack::unpack(soundfont::FLUID_PACKED).expect("bundled SoundFont");
    assert_eq!(
        sf2_subset::subset(&bundled, &needs).expect("subset"),
        bundled
    );
}
