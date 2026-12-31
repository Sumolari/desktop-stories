//! Writes the made-up files of Indiana Jones to a folder, to try them in the original
//! program or in ours: `cargo run -p da-test-files --example write_indy_files -- FOLDER`.

use std::path::PathBuf;

use da_test_files::indy;

fn main() -> std::io::Result<()> {
    let folder = PathBuf::from(std::env::args_os().nth(1).expect("the name of a folder"));
    std::fs::write(folder.join("DESKTOP.DAW"), indy::data_file())?;
    std::fs::write(folder.join("DESKADV.EXE"), indy::program_file())
}
