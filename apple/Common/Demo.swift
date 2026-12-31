import Foundation

/// The arguments with which the app plays by itself, in all builds (crates/da-pilot):
/// - `--demo`: a computer player plays small random worlds of the games, one after the other;
/// - `--demo-game GAME`, `--demo-size SIZE`, `--demo-seed NUMBER`, `--demo-difficulty N`,
///   `--demo-ticks NUMBER`: the same with these worlds;
/// - `--demo-record FOLDER`: the same as `--demo`, with a record of each game in FOLDER;
/// - `--replay FOLDER`: the game of one record again.
///
/// The options and the saves of the player do not change.
enum Demo {
    static let program: UiProgram? = {
        if let folder = value("--replay") {
            return .replay(folder: path(folder))
        }
        let record = value("--demo-record").map(path)
        let options = Dictionary(uniqueKeysWithValues: demoFlags().compactMap { flag in
            value(flag).map { (flag, $0) }
        })
        let plays = arguments.contains("--demo") || record != nil || !options.isEmpty
        return plays ? .demo(record: record, options: options) : nil
    }()

    /// The games with files that the player gave. Empty: only those of a debug build.
    static var games: [UiGame] { storedGames(folder: GameFiles.storedFolder.path) }

    /// The game that the app loads first.
    static let firstGame: UiGame? = {
        guard let program else { return nil }
        do {
            return try firstGameOfProgram(program: program, games: games)
        } catch {
            stop(error)
        }
    }()

    /// Wrong arguments end the app: nobody sits at a demo to answer a question.
    static func stop(_ error: Error) -> Never {
        FileHandle.standardError.write(Data("demo: \(error)\n".utf8))
        exit(EXIT_FAILURE)
    }

    private static let arguments = ProcessInfo.processInfo.arguments

    private static func value(_ name: String) -> String? {
        guard let at = arguments.firstIndex(of: name) else { return nil }
        guard at + 1 < arguments.count else {
            stop(CocoaError(.fileNoSuchFile, userInfo: [NSLocalizedDescriptionKey: "\(name) needs a value"]))
        }
        return arguments[at + 1]
    }

    /// On iOS and tvOS, a path with no `/` at its start is in a folder where the app can
    /// write: Documents, or Caches on a real Apple TV.
    private static func path(_ path: String) -> String {
        #if os(iOS)
        let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        #elseif os(tvOS)
        let folder = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
        #else
        let folder = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        #endif
        return URL(fileURLWithPath: path, relativeTo: folder.appendingPathComponent("", isDirectory: true)).path
    }
}
