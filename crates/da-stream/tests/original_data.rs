//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_engine::Outcome;
use da_formats::GameData;
use da_script::InputScript;
use da_stream::{Format, Reader, Writer};

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_long_run_gives_back_the_same_states_in_both_formats() {
    let game = load();
    let script = InputScript::random(3, 69, 600);
    let start = script.start(&game).unwrap();
    let outcomes = start.run(&game, script.commands());
    for format in [Format::JsonLines, Format::Protobuf] {
        let mut writer = Writer::new(format, Vec::new(), &start).unwrap();
        for outcome in &outcomes {
            writer.write(outcome).unwrap();
        }
        let bytes = writer.finish().unwrap();
        println!(
            "{format:?}: {} bytes for {} outcomes, {} bytes for each",
            bytes.len(),
            outcomes.len(),
            bytes.len() / (outcomes.len() + 1)
        );
        let reader = Reader::new(format, bytes.as_slice()).unwrap();
        assert_eq!(reader.start(), &start);
        let read: Vec<Outcome> = reader.map(Result::unwrap).collect();
        assert!(read == outcomes, "{format:?} changed the run");
    }
}
