//! With the feature `bundled-soundfont`, unpacks the bundled SoundFont into `OUT_DIR`, so
//! that the program holds it ready to read: its unpack took 100 ms on the Apple TV HD.
//! The repository keeps only the smaller packed file.
//!
//! The build script compiles `src/sf2_pack.rs` again on its own, so it gives that file the
//! two names that it takes from the crate: `Error` and `soundfont::sample_data_range`.

use std::path::Path;

#[allow(
    dead_code,
    reason = "the build script uses only the unpack of the module"
)]
#[path = "src/sf2_pack.rs"]
mod sf2_pack;

const PACKED: &str = "banks/fluidr3mono-gm-22050-game.sf2pack";

#[allow(dead_code, reason = "only the unpack makes these errors")]
#[derive(Debug)]
enum Error {
    NotThisKind(&'static str),
    Unsupported(String),
    Truncated(&'static str),
}

mod soundfont {
    pub fn sample_data_range(_: &[u8]) -> Result<std::ops::Range<usize>, crate::Error> {
        Err(crate::Error::Unsupported(
            "pack in a build script".to_owned(),
        ))
    }
}

fn main() {
    println!("cargo::rerun-if-changed={PACKED}");
    println!("cargo::rerun-if-changed=src/sf2_pack.rs");
    if std::env::var_os("CARGO_FEATURE_BUNDLED_SOUNDFONT").is_none() {
        return;
    }
    let packed = std::fs::read(PACKED).expect("the bundled SoundFont");
    let sf2 = sf2_pack::unpack(&packed).expect("a packed SoundFont");
    let out = std::env::var_os("OUT_DIR").expect("OUT_DIR");
    std::fs::write(Path::new(&out).join("fluid.sf2"), sf2).expect("write the SoundFont");
}
