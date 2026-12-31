import Foundation
import UniformTypeIdentifiers

/// The files of an original game. The app does not include them: debug builds copy the
/// files of a folder of `binary/` into the app (folder `GameFiles`), and else the player
/// chooses them once, and the app keeps a copy in its own folder.
struct GameFiles {
    /// The game files inside the app, in debug builds.
    static var bundledFolder: URL? {
        askForFiles ? nil : Bundle.main.resourceURL?.appendingPathComponent("GameFiles")
    }

    /// The folder of the copies for Desktop Adventures: the Rust side puts the folder of Yoda
    /// Stories and the note of the last game beside it (`GameFolders`).
    static var storedFolder: URL {
        givenFiles.appendingPathComponent("GameFiles", isDirectory: true)
    }

    /// The folder of the copies for `game`.
    static func storedFolder(of game: UiGame) -> URL {
        URL(fileURLWithPath: storedGameFolder(folder: storedFolder.path, game: game), isDirectory: true)
    }

    /// The files that the player gives, until Play puts them in the folder of their game.
    static var newFolder: URL {
        givenFiles.appendingPathComponent("NewGameFiles", isDirectory: true)
    }

    /// The files that a computer sends to the files screen of iOS, until Play.
    private static var receivedFolder: URL {
        givenFiles.appendingPathComponent("ReceivedGameFiles", isDirectory: true)
    }

    private static var receivedFolders: [URL] {
        [UiGame.indianaJones, .yodaStories].map { game in
            URL(fileURLWithPath: storedGameFolder(folder: receivedFolder.path, game: game),
                isDirectory: true)
        }
    }

    /// The folders of the file server of the files screen of iOS.
    static var receiveFolders: ShareFolders {
        ShareFolders(saves: savesFolder.path, thumbnails: thumbnailsFolder.path,
                     game: receivedFolder.path, bundledGame: nil)
    }

    /// Adds the files that a computer sent to those that the player gives.
    static func storeReceived() -> Stored {
        let names = Set(receivedFolders.flatMap { GameFiles(folder: $0).files.keys })
        for deleted in receivedNames.subtracting(names) {
            try? FileManager.default.removeItem(at: newFolder.appendingPathComponent(deleted))
        }
        receivedNames = names
        return store(receivedFolders)
    }

    /// The names of the files that the computer sent, to find those that it deletes.
    private static var receivedNames: Set<String> = []

    private static var givenFiles: URL { askForFiles ? testFolder : appSupport }

    /// Removes the files that the player gave and that no game uses.
    static func removeNewFiles() {
        for folder in [newFolder] + receivedFolders {
            try? FileManager.default.removeItem(at: folder)
        }
    }

    /// Puts the files in `newFolder` in place of the files of the same game.
    static func useNewFiles() throws {
        _ = try replaceStoredGame(folder: storedFolder.path, new: newFolder.path)
    }

    /// The game `game` from its kept files, as the game that the app plays now.
    static func otherGame(_ game: UiGame) throws -> (Game, GameFiles) {
        let files = GameFiles(folder: storedFolder(of: game))
        guard let data = files.data, let program = files.program else {
            throw CocoaError(.fileNoSuchFile)
        }
        let made = try Game(
            daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
        if Demo.program == nil {
            try notePlayedGame(folder: storedFolder.path, game: game)
        }
        return (made, files)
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
        #if os(tvOS)
        return tvFolder
        #else
        let folder = appFolder(in: .applicationSupportDirectory)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
        #endif
    }

    /// The folder of the app in `place`. The folder of an earlier version, with another name,
    /// gets the new name; when it cannot move, the app goes on with it, so that the player
    /// loses nothing.
    private static func appFolder(in place: FileManager.SearchPathDirectory) -> URL {
        let manager = FileManager.default
        let base = manager.urls(for: place, in: .userDomainMask)[0]
        let folder = base.appendingPathComponent("Desktop Stories", isDirectory: true)
        let old = base.appendingPathComponent("DeskAdv", isDirectory: true)
        if manager.fileExists(atPath: old.path), !manager.fileExists(atPath: folder.path) {
            try? manager.moveItem(at: old, to: folder)
            if !manager.fileExists(atPath: folder.path) { return old }
        }
        return folder
    }

    /// The saved games: the save picker lists this folder. On iOS it is in Documents, which
    /// the Files app and the Finder show.
    static var savesFolder: URL {
        if askForFiles {
            return FileManager.default.temporaryDirectory
                .appendingPathComponent("TestSaves", isDirectory: true)
        }
        #if os(iOS)
        let base = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let folder = base.appendingPathComponent("Saves", isDirectory: true)
        #else
        let folder = appSupport.appendingPathComponent("Saves", isDirectory: true)
        #endif
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    /// Earlier versions kept only the last game, in a file of its own: it becomes an autosave.
    static func moveKeptGame() {
        let name = String(format: "AUTO%08X.WLD", UInt32.random(in: .min ... .max))
        try? FileManager.default.moveItem(
            at: appSupport.appendingPathComponent("kept-game.wld"),
            to: savesFolder.appendingPathComponent(name))
    }

    /// The thumbnails of the saves: a cache, which the UI makes again when it is gone.
    static var thumbnailsFolder: URL {
        appFolder(in: .cachesDirectory).appendingPathComponent("Thumbnails", isDirectory: true)
    }

    /// The noise textures of the renderer: a cache, which the renderer makes again when it
    /// is gone.
    static var texturesFolder: URL {
        appFolder(in: .cachesDirectory).appendingPathComponent("Textures", isDirectory: true)
    }

    /// The folders of the save picker, and of Share files on tvOS.
    static var shareFolders: ShareFolders {
        ShareFolders(saves: savesFolder.path, thumbnails: thumbnailsFolder.path,
                     game: storedFolder.path, bundledGame: bundledFolder?.path)
    }

    #if os(tvOS)
    /// The folder of the app on the TV: the first of Documents, Application Support and
    /// Caches where the app can write. A real Apple TV lets an app write only in Caches,
    /// which the system can empty when it needs room; the tvOS Simulator also lets it
    /// write in Documents. The data of an earlier version in Caches moves once to a folder
    /// that lasts. The probe writes a file in each place (tens of milliseconds at the start
    /// on the Apple TV HD), so the app keeps the place that it found for the same system
    /// version, while its folder is there.
    private static let tvFolder: URL = {
        let manager = FileManager.default
        let places: [FileManager.SearchPathDirectory] = [
            .documentDirectory, .applicationSupportDirectory, .cachesDirectory,
        ]
        let folder = appFolder(in:)
        let caches = folder(.cachesDirectory)
        let system = ProcessInfo.processInfo.operatingSystemVersionString
        let defaults = UserDefaults.standard
        if let kept = defaults.dictionary(forKey: tvFolderKey),
           kept["system"] as? String == system,
           let raw = kept["place"] as? UInt,
           let place = FileManager.SearchPathDirectory(rawValue: raw),
           places.contains(place),
           manager.fileExists(atPath: folder(place).path) {
            return folder(place)
        }
        for place in places {
            let found = folder(place)
            guard canWrite(in: found) else { continue }
            if found != caches {
                moveContents(of: caches, to: found)
            }
            defaults.set(["system": system, "place": place.rawValue], forKey: tvFolderKey)
            print("app folder: \(found.path)")
            return found
        }
        try? manager.createDirectory(at: caches, withIntermediateDirectories: true)
        return caches
    }()

    private static let tvFolderKey = "appFolder"

    private static func canWrite(in folder: URL) -> Bool {
        let manager = FileManager.default
        let probe = folder.appendingPathComponent(".probe")
        do {
            try manager.createDirectory(at: folder, withIntermediateDirectories: true)
            try Data([1]).write(to: probe)
            try manager.removeItem(at: probe)
            return true
        } catch {
            return false
        }
    }

    /// Moves each item of `old` that `new` does not have, but the thumbnails (a cache).
    private static func moveContents(of old: URL, to new: URL) {
        let manager = FileManager.default
        let items = (try? manager.contentsOfDirectory(at: old, includingPropertiesForKeys: nil)) ?? []
        for item in items where item.lastPathComponent != "Thumbnails" {
            let target = new.appendingPathComponent(item.lastPathComponent)
            if !manager.fileExists(atPath: target.path) {
                try? manager.moveItem(at: item, to: target)
            }
        }
    }
    #endif

    /// The kinds of the files that the game can use, for the file box: the data, the
    /// program, the sounds, the music, the help and the drivers, each unpacked and packed
    /// (the last letter of the extension is `_`).
    static let contentTypes: [UTType] = extensions.compactMap { UTType(filenameExtension: $0) }

    /// The extensions of the files that the game can use, unpacked and packed.
    static let extensions = ["daw", "dta", "exe", "wav", "mid", "hlp", "drv", "vxd"]
        .flatMap { [$0, String($0.dropLast()) + "_"] }

    /// Whether the game can use a file with the extension of `url` (in any case).
    static func isGameFile(_ url: URL) -> Bool {
        extensions.contains(url.pathExtension.lowercased())
    }

    /// The files of one folder by their lowercase names.
    let files: [String: URL]
    /// The game data and the program, of the game that has both, else the one that is there.
    let data: URL?
    let program: URL?

    /// The files of the game to play: the last one that the player gave or played, else those
    /// in the app.
    static func find() -> GameFiles? {
        if let game = Demo.firstGame ?? storedGame(folder: storedFolder.path) {
            return GameFiles(folder: storedFolder(of: game))
        }
        guard let bundledFolder else { return nil }
        let files = GameFiles(folder: bundledFolder)
        return files.data != nil && files.program != nil ? files : nil
    }

    /// What the files screen shows: the files that the player gives now, else those of the game.
    static var shown: GameFiles {
        let new = GameFiles(folder: newFolder)
        return new.files.isEmpty ? find() ?? GameFiles(folder: storedFolder) : new
    }

    init(folder: URL) {
        let urls = (try? FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: nil)) ?? []
        let files = Dictionary(
            urls.map { ($0.lastPathComponent.lowercased(), $0) },
            uniquingKeysWith: { first, _ in first })
        self.files = files
        let needed = neededGameFiles().map { names in names.map { Self.file(named: $0, in: files) } }
        let game = needed.first { !$0.contains(nil) } ?? needed.first { $0.contains { $0 != nil } }
        data = game?[0]
        program = game?[1]
    }

    /// The file with the unpacked name `name`, or its packed form: the last letter of the
    /// extension is `_` (for example `push.wa_` for `push.wav`).
    func file(named name: String) -> URL? {
        Self.file(named: name, in: files)
    }

    private static func file(named name: String, in files: [String: URL]) -> URL? {
        files[name] ?? files[String(name.dropLast()) + "_"]
    }

    /// The files that the game can read, for the files screen and Options.
    var given: UiGameFiles { given(known: []) }

    /// [`given`], with the files of `known` (lowercase names) taken as good without a check:
    /// the files that the game read already.
    func given(known: Set<String>) -> UiGameFiles {
        let names = files.filter {
            known.contains($0.key) || Self.check($0.key, at: $0.value) == true
        }.keys
        return givenGameFiles(names: names.sorted())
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
        /// Two complete games: the app kept none of the files of `waiting` until the player
        /// chooses a game.
        var choice: [UiGameFiles] = []
        var waiting: [URL] = []
        /// A file of an other game, which the app did not keep.
        var notUsed: String?

        /// What the player must know, if anything.
        var problem: String? {
            let shown = 3
            if refused.isEmpty {
                return copied == 0 && choice.isEmpty && notUsed == nil ? Texts.text("apple-files-none") : nil
            }
            let names = refused.sorted().prefix(shown).joined(separator: ", ")
            return Texts.text("apple-files-refused", refused.count > shown ? names + "…" : names)
        }
    }

    /// Copies the game files that the player gave (dropped or chosen files, and the game
    /// files in dropped or chosen folders, with their subfolders) into `folder`. Other
    /// files, and those that the game cannot read, stay out; `arrangeGameFiles` decides which
    /// of the others stay. `chosen`: the answer of the player to `Stored.choice`.
    @discardableResult
    static func store(
        _ urls: [URL], in folder: URL = newFolder, chosen: UiGame? = nil
    ) -> Stored {
        if let chosen, folder == newFolder {
            // The other game stays for later.
            let other: UiGame = chosen == .yodaStories ? .indianaJones : .yodaStories
            store(urls, in: storedFolder(of: other), chosen: other)
        }
        let manager = FileManager.default
        try? manager.createDirectory(at: folder, withIntermediateDirectories: true)
        var stored = Stored()
        let scoped = urls.filter { $0.startAccessingSecurityScopedResource() }
        defer { scoped.forEach { $0.stopAccessingSecurityScopedResource() } }
        let valid = urls.enumerated().flatMap { index, url in
            gameFiles(at: url).map { (path: "\(index)/\($0.path)", url: $0.url) }
        }.filter { file in
            let name = file.url.lastPathComponent.lowercased()
            let valid = check(name, at: file.url)
            if valid == false {
                stored.refused.insert(name)
            }
            return valid == true
        }
        let arranged = arrangeGameFiles(
            kept: Array(GameFiles(folder: folder).files.keys), new: valid.map(\.path), chosen: chosen)
        for old in arranged.remove {
            try? manager.removeItem(at: folder.appendingPathComponent(old))
        }
        for index in arranged.keep {
            let file = valid[Int(index)].url
            let target = folder.appendingPathComponent(file.lastPathComponent.lowercased())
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
        stored.choice = arranged.choice
        stored.waiting = arranged.choice.isEmpty ? [] : urls
        stored.notUsed = arranged.notUsed
        return stored
    }

    /// The game files at `url`: the file itself, or the files in the folder and its
    /// subfolders, each with its path from `url`.
    private static func gameFiles(at url: URL) -> [(path: String, url: URL)] {
        let isFolder = (try? url.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory ?? false
        guard isFolder else {
            return isGameFile(url) ? [(url.lastPathComponent, url)] : []
        }
        guard let found = FileManager.default.enumerator(
            at: url, includingPropertiesForKeys: [.isDirectoryKey],
            options: [.skipsHiddenFiles, .skipsPackageDescendants]) else { return [] }
        var files: [(path: String, url: URL)] = []
        while let file = found.nextObject() as? URL {
            if isGameFile(file) {
                files.append((file.pathComponents.suffix(found.level).joined(separator: "/"), file))
            }
        }
        return files
    }

    /// Copies the game files at `url` to `folder`, with their subfolders, for files that are
    /// there only for a short time.
    static func keepForNow(_ url: URL, in folder: URL) {
        let manager = FileManager.default
        for file in gameFiles(at: url) {
            let target = folder.appendingPathComponent(file.path)
            try? manager.createDirectory(
                at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? manager.copyItem(at: file.url, to: target)
        }
    }
}

/// What the files screen shows.
struct FilesState {
    /// Files of two games change the texts and the buttons of the screen.
    enum Kind { case list, mixed, choice }

    var given: UiGameFiles
    var stored = GameFiles.Stored()
    var error: String?

    var kind: Kind { !stored.choice.isEmpty ? .choice : given.mixed ? .mixed : .list }
    /// The game that gives the colors.
    var game: UiGame? { kind == .choice ? nil : given.game }
    /// The title and the text under it.
    func header(changes: Bool, intro: String) -> (title: String, text: String) {
        switch kind {
        case .choice:
            (Texts.text("apple-files-choice-title"), Texts.text("apple-files-choice-intro"))
        case .mixed:
            (Texts.text("apple-files-mixed-title"), Texts.text("apple-files-mixed-intro"))
        case .list where changes:
            (Texts.text("apple-files-change-title"), Texts.text("apple-files-change-intro"))
        case .list:
            (Texts.text("apple-files-title"), intro)
        }
    }

    /// The file that has no use, or the names of the two games while the game is not known.
    var notes: [(game: UiGame, lines: [String])] {
        guard error == nil, kind != .choice else { return [] }
        guard given.game != nil else {
            return [UiGame.indianaJones, .yodaStories].map { ($0, [$0.name]) }
        }
        guard let file = stored.notUsed, let game = gameOfFile(name: file) else { return [] }
        let from = switch game {
        case .indianaJones: Texts.text("apple-files-from-indy")
        case .yodaStories: Texts.text("apple-files-from-yoda")
        }
        return [(game, [Texts.text("apple-files-not-used", file), from])]
    }
}

extension UiGameFiles {
    /// The game can start: both needed files are there.
    var ready: Bool { game != nil && data != nil && program != nil }

    /// The game data is from one game and the program from the other.
    var mixed: Bool { game == nil && data != nil && program != nil }

    /// What a complete game has, for its card.
    var contents: String {
        var words = [Texts.text("apple-files-choice-needed")]
        if sounds > 0 { words.append(Texts.text("apple-files-choice-sounds", String(sounds))) }
        if music > 0 { words.append(Texts.text("apple-files-choice-music", String(music))) }
        if help != nil { words.append(Texts.text("apple-files-choice-help")) }
        return words.joined(separator: ", ")
    }

    /// The game of the needed file `name` when the files are mixed.
    func mixedGame(of name: String) -> UiGame? { mixed ? gameOfFile(name: name) : nil }
}
