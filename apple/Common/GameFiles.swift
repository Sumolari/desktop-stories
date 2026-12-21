import Foundation
import UniformTypeIdentifiers

/// The files of the original game. The app does not include them: debug builds copy the
/// files of `binary/` into the app (folder `GameFiles`), and else the player chooses them
/// once, and the app keeps a copy in its own folder.
struct GameFiles {
    /// The game data, `desktop.daw` or its packed form `desktop.da_`.
    static let dataNames = ["desktop.daw", "desktop.da_"]
    /// The program, `deskadv.exe` or its packed form `deskadv.ex_`.
    static let programNames = ["deskadv.exe", "deskadv.ex_"]

    /// The folders with game files, in the order of use: the files that the player gave win.
    static var folders: [URL] {
        var folders = [storedFolder]
        if !askForFiles, let bundled = Bundle.main.resourceURL?.appendingPathComponent("GameFiles") {
            folders.append(bundled)
        }
        return folders
    }

    /// The copies of the files that the player chose.
    static var storedFolder: URL {
        askForFiles ? testFolder : appSupport.appendingPathComponent("GameFiles", isDirectory: true)
    }

    /// The files that the player gives to change those of the running game, until Play puts
    /// them in `storedFolder`.
    static var newFolder: URL {
        appSupport.appendingPathComponent("NewGameFiles", isDirectory: true)
    }

    /// Removes the files in `newFolder`.
    static func removeNewFiles() {
        try? FileManager.default.removeItem(at: newFolder)
    }

    /// Puts the files in `newFolder` in place of all the files in `storedFolder`.
    static func useNewFiles() throws {
        let manager = FileManager.default
        if manager.fileExists(atPath: storedFolder.path) {
            _ = try manager.replaceItemAt(storedFolder, withItemAt: newFolder)
        } else {
            try manager.moveItem(at: newFolder, to: storedFolder)
        }
    }

    /// Debug builds: with the argument `--ask-for-files`, the app uses neither the files of
    /// the app nor the copies of an earlier choice, so it asks for the files, as a release
    /// build without files. The chosen files go to an empty test folder, which the next run
    /// with the argument empties again.
    #if DEBUG
    static let askForFiles = ProcessInfo.processInfo.arguments.contains("--ask-for-files")
    #else
    static let askForFiles = false
    #endif

    private static let testFolder: URL = {
        let folder = appSupport.appendingPathComponent("TestGameFiles", isDirectory: true)
        try? FileManager.default.removeItem(at: folder)
        return folder
    }()

    /// The options of the game (`DESKADV.INI` of the original).
    static var profileURL: URL {
        appSupport.appendingPathComponent("DESKADV.INI")
    }

    static var appSupport: URL {
        if let folder = Playtest.folder {
            return folder
        }
        // tvOS gives an app no lasting local folder: only Caches, which the system can empty
        // when it needs room.
        #if os(tvOS)
        let place = FileManager.SearchPathDirectory.cachesDirectory
        #else
        let place = FileManager.SearchPathDirectory.applicationSupportDirectory
        #endif
        let base = FileManager.default.urls(for: place, in: .userDomainMask)[0]
        let folder = base.appendingPathComponent("DeskAdv", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    /// The kinds of the files that the game can use, for the file box: the data, the
    /// program, the sounds, the music, the help and the drivers, each unpacked and packed
    /// (the last letter of the extension is `_`).
    static let contentTypes: [UTType] = extensions.compactMap { UTType(filenameExtension: $0) }

    /// The extensions of the files that the game can use, unpacked and packed.
    static let extensions = ["daw", "exe", "wav", "mid", "hlp", "drv", "vxd"]
        .flatMap { [$0, String($0.dropLast()) + "_"] }

    /// Whether the game can use a file with the extension of `url` (in any case).
    static func isGameFile(_ url: URL) -> Bool {
        extensions.contains(url.pathExtension.lowercased())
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

    /// What the files screen and Options show of the files: the names of the game data, the
    /// program and the help, if there, and the counts of the sound and music files.
    struct Given {
        let data: String?
        let program: String?
        let sounds: Int
        let music: Int
        let help: String?

        /// The game can start: both needed files are there.
        var ready: Bool { data != nil && program != nil }
    }

    /// The files that the game can read.
    var given: Given {
        let names = files.filter { Self.check($0.key, at: $0.value) == true }.keys
        func name(_ url: URL?) -> String? {
            url.map { $0.lastPathComponent.lowercased() }.flatMap { names.contains($0) ? $0 : nil }
        }
        func count(_ extensions: [String]) -> Int {
            names.filter { extensions.contains(URL(fileURLWithPath: $0).pathExtension) }.count
        }
        return Given(
            data: name(data), program: name(program),
            sounds: count(["wav", "wa_"]), music: count(["mid", "mi_"]),
            help: name(file(named: "deskadv.hlp")))
    }

    /// Whether the game can read the file; nil when it has no use for a file with this name.
    private static func check(_ name: String, at url: URL) -> Bool? {
        checkGameFile(name: name, bytes: (try? Data(contentsOf: url)) ?? Data())
    }

    /// What `store` did with the files that the player gave.
    struct Stored {
        var copied = 0
        /// The names of the files that the game cannot read.
        var refused: Set<String> = []

        static func += (all: inout Stored, more: Stored) {
            all.copied += more.copied
            all.refused.formUnion(more.refused)
        }

        /// What the player must know, if anything.
        var problem: String? {
            let shown = 3
            if refused.isEmpty {
                return copied == 0 ? Texts.text("apple-files-none") : nil
            }
            let names = refused.sorted().prefix(shown).joined(separator: ", ")
            return Texts.text("apple-files-refused", refused.count > shown ? names + "…" : names)
        }
    }

    /// Copies the game files that the player gave (dropped or chosen files, and the game
    /// files in dropped or chosen folders, with their subfolders) into `folder`. Other
    /// files, and those that the game cannot read, stay out.
    @discardableResult
    static func store(_ urls: [URL], in folder: URL = storedFolder) -> Stored {
        let manager = FileManager.default
        try? manager.createDirectory(at: folder, withIntermediateDirectories: true)
        var stored = Stored()
        for url in urls {
            let scoped = url.startAccessingSecurityScopedResource()
            defer {
                if scoped { url.stopAccessingSecurityScopedResource() }
            }
            for file in gameFiles(at: url) {
                let name = file.lastPathComponent.lowercased()
                guard let valid = check(name, at: file) else { continue }
                guard valid else {
                    stored.refused.insert(name)
                    continue
                }
                let target = folder.appendingPathComponent(name)
                do {
                    if manager.fileExists(atPath: target.path) {
                        try manager.removeItem(at: target)
                    }
                    try manager.copyItem(at: file, to: target)
                    stored.copied += 1
                } catch {
                    print("game files: \(file.lastPathComponent) not copied (\(error))")
                }
            }
        }
        return stored
    }

    /// The game files at `url`: the file itself, or the files in the folder and its
    /// subfolders.
    private static func gameFiles(at url: URL) -> [URL] {
        let isFolder = (try? url.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory ?? false
        guard isFolder else { return isGameFile(url) ? [url] : [] }
        let found = FileManager.default.enumerator(
            at: url, includingPropertiesForKeys: [.isDirectoryKey],
            options: [.skipsHiddenFiles, .skipsPackageDescendants])
        return (found?.allObjects as? [URL] ?? []).filter(isGameFile)
    }
}
