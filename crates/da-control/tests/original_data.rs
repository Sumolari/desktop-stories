//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_control::Controller;
use da_formats::GameData;

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_picture_of_the_game_is_a_png_file() {
    let mut controller = Controller::new(load());
    controller.new_game("zone 69\n7 -\n").unwrap();
    let png = controller.png(true).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let picture = controller.picture(false).unwrap();
    let view = da_render::VIEW_SIZE;
    assert_eq!((picture.width, picture.height), (view, view));
}
