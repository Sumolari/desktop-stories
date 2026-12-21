import Foundation

/// The play test (crates/da-playtest): a debug build with the argument `--playtest FOLDER`
/// plays the plan in that folder by itself, writes the record and the result there, and
/// stops. The app then keeps all its own files in the folder too, so the options and the
/// games of the player do not change.
enum Playtest {
    static let folder: URL? = Bench.argument("--playtest").map {
        URL(fileURLWithPath: $0, isDirectory: true)
    }

    private static var fullSpeed: NSObjectProtocol?

    /// macOS slows down an app that nobody looks at (App Nap), for example a window under
    /// the window of another play: then the player thinks for minutes and the play test
    /// takes the app for hung.
    static func keepFullSpeed() {
        fullSpeed = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .latencyCritical], reason: "The play test runs")
    }
}
