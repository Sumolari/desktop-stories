import Foundation

/// The play test (crates/da-playtest): a debug build with the argument `--playtest FOLDER`
/// plays the plan in that folder by itself, writes the record and the result there, and
/// stops. The app then keeps all its own files in the folder too, so the options and the
/// games of the player do not change.
enum Playtest {
    static let folder: URL? = Bench.argument("--playtest").map {
        URL(fileURLWithPath: $0, isDirectory: true)
    }
}
