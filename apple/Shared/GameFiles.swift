import Foundation

/// The files of the original game. The app does not include them: debug builds copy the
/// files of `binary/` into the app (folder `GameFiles`), and else the player chooses them
/// once, and the app keeps a copy in its own folder.
struct GameFiles {
    /// The game data, `desktop.daw` or its packed form `desktop.da_`.
    static let dataNames = ["desktop.daw", "desktop.da_"]
    /// The program, `deskadv.exe` or its packed form `deskadv.ex_`.
    static let programNames = ["deskadv.exe", "deskadv.ex_"]

    /// The folders with game files, in the order of use.
    static var folders: [URL] {
        var folders = [storedFolder]
        if let bundled = Bundle.main.resourceURL?.appendingPathComponent("GameFiles") {
            folders.insert(bundled, at: 0)
        }
        return folders
    }

    /// The copies of the files that the player chose.
    static var storedFolder: URL {
        appSupport.appendingPathComponent("GameFiles", isDirectory: true)
    }

    /// The options of the game (`DESKADV.INI` of the original).
    static var profileURL: URL {
        appSupport.appendingPathComponent("DESKADV.INI")
    }

    static var appSupport: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let folder = base.appendingPathComponent("DeskAdv", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    /// The files of one folder by their lowercase names.
    let files: [String: URL]

    /// The files of the first folder that has the game data and the program.
    static func find() -> GameFiles? {
        for folder in folders {
            let files = GameFiles(folder: folder)
            if files.data != nil && files.program != nil {
                return files
            }
        }
        return nil
    }

    init(folder: URL) {
        let urls = (try? FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: nil)) ?? []
        files = Dictionary(
            urls.map { ($0.lastPathComponent.lowercased(), $0) },
            uniquingKeysWith: { first, _ in first })
    }

    var data: URL? { Self.dataNames.lazy.compactMap { files[$0] }.first }
    var program: URL? { Self.programNames.lazy.compactMap { files[$0] }.first }

    /// The file with the unpacked name `name`, or its packed form: the last letter of the
    /// extension is `_` (for example `push.wa_` for `push.wav`).
    func file(named name: String) -> URL? {
        if let url = files[name] {
            return url
        }
        return files[String(name.dropLast()) + "_"]
    }

    /// Copies the files that the player chose into the app folder. Returns the names of
    /// the files that could not be copied.
    static func store(_ urls: [URL]) -> [String] {
        let manager = FileManager.default
        try? manager.createDirectory(at: storedFolder, withIntermediateDirectories: true)
        var failed: [String] = []
        for url in urls {
            let scoped = url.startAccessingSecurityScopedResource()
            defer {
                if scoped { url.stopAccessingSecurityScopedResource() }
            }
            let target = storedFolder.appendingPathComponent(url.lastPathComponent.lowercased())
            do {
                if manager.fileExists(atPath: target.path) {
                    try manager.removeItem(at: target)
                }
                try manager.copyItem(at: url, to: target)
            } catch {
                failed.append(url.lastPathComponent)
            }
        }
        return failed
    }
}
