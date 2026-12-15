import Foundation
import QuartzCore
import SwiftUI
import UniformTypeIdentifiers

/// How the app shows the game.
enum Presentation: String, CaseIterable, Identifiable {
    /// The window of the original, drawn by the game.
    case classic
    /// The play area, drawn by the game, with native controls for the other parts.
    case native

    var id: String { rawValue }

    var title: String {
        switch self {
        case .classic: return "Ventana original"
        case .native: return "Controles nativos"
        }
    }
}

#if !os(tvOS)
/// A world file of "Guardar Mundo", for the save box of the system. tvOS has no file
/// boxes, so it has no world files.
struct WorldDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.data] }
    var data: Data

    init(data: Data) {
        self.data = data
    }

    init(configuration: ReadConfiguration) throws {
        data = configuration.file.regularFileContents ?? Data()
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
#endif

/// The game of the app: it reads the game files, runs the frames, and gives the pictures
/// to a [`PictureSurface`].
final class GameModel: ObservableObject {
    enum Phase {
        case missingFiles(String)
        case running
    }

    @Published private(set) var phase: Phase = .missingFiles("")
    @Published var presentation: Presentation = .classic {
        didSet { needsPicture = true }
    }
    /// The window parts for the native controls; it changes only when they change.
    @Published private(set) var hud: Hud?
    @Published private(set) var status = ""
    #if !os(tvOS)
    /// "Guardar Mundo" asked for a save box with this file.
    @Published var worldToSave: WorldDocument?
    #endif
    @Published var worldFileName = "SAVEGAME.WLD"
    /// "Abrir Mundo" asked for an open box.
    @Published var openingWorld = false

    let surface = PictureSurface()
    private(set) var game: Game?
    private(set) var layout: Layout?
    private var audio: AudioOutput?
    private let gamepads = Gamepads()
    private var savedProfileChanges: UInt64 = 0
    private var needsPicture = true
    private var itemImages: [UInt16: CGImage] = [:]
    #if os(iOS) || os(tvOS)
    private var displayLink: CADisplayLink?
    #else
    private var timer: Timer?
    #endif

    init() {
        surface.model = self
        load()
    }

    /// The clock of all game times, in milliseconds.
    static var now: Double { CACurrentMediaTime() * 1000 }

    /// Reads the game files and starts the frame loop, or asks for the files.
    func load() {
        guard let files = GameFiles.find(),
              let dataURL = files.data, let programURL = files.program
        else {
            phase = .missingFiles(
                "Faltan los archivos del juego: desktop.daw (o desktop.da_) y deskadv.exe "
                    + "(o deskadv.ex_), con los sonidos y la ayuda de su carpeta.")
            return
        }
        do {
            let game = try Game(
                daw: try Data(contentsOf: dataURL), exe: try Data(contentsOf: programURL),
                firstZone: 0)
            let profile = (try? String(contentsOf: GameFiles.profileURL, encoding: .utf8)) ?? ""
            game.loadProfile(text: profile)
            savedProfileChanges = game.profileChanges()
            #if DEBUG
            // Debug mode (a development tool) is only in debug builds of the app.
            game.setDebugMode(on: true)
            // Debug builds only: the instruments of the Windows 3.11 and Windows 95
            // synthesizers, which only debug mode can select.
            for name in game.driverFileNames() {
                if let url = files.file(named: name), let bytes = try? Data(contentsOf: url) {
                    try? game.addDriverFile(name: name, bytes: bytes)
                }
            }
            #endif
            for name in game.soundFiles() {
                if let url = files.file(named: name), let bytes = try? Data(contentsOf: url) {
                    try? game.addSoundFile(name: name, bytes: bytes)
                }
            }
            if let url = files.file(named: game.helpFileName()),
               let bytes = try? Data(contentsOf: url) {
                try? game.addHelpFile(bytes: bytes)
            }
            // The original starts a game in a new world at its start, without a key.
            try? game.startWorld()
            self.game = game
            layout = game.layout()
            audio = AudioOutput(game: game)
            phase = .running
            startFrames()
        } catch {
            phase = .missingFiles("No se pueden leer los archivos del juego: \(error)")
        }
    }

    /// Keeps the files that the player chose, and starts the game with them.
    func use(files urls: [URL]) {
        let failed = GameFiles.store(urls)
        load()
        if !failed.isEmpty, case .missingFiles(let text) = phase {
            phase = .missingFiles(text + " No se pudieron copiar: " + failed.joined(separator: ", "))
        }
    }

    private func startFrames() {
        #if os(iOS) || os(tvOS)
        displayLink?.invalidate()
        let link = CADisplayLink(target: self, selector: #selector(step))
        link.add(to: .main, forMode: .common)
        displayLink = link
        #else
        timer?.invalidate()
        let timer = Timer(timeInterval: 1.0 / 120.0, repeats: true) { [weak self] _ in
            self?.step()
        }
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
        #endif
    }

    @objc private func step() {
        guard let game else { return }
        let now = Self.now
        gamepads.poll(game: game, timeMs: now)
        if game.frame(timeMs: now) || needsPicture {
            needsPicture = false
            showPicture(game)
        }
        serveRequests(game)
        if game.profileChanges() != savedProfileChanges {
            saveProfile(game)
        }
        for line in game.takeLog() {
            print(line)
        }
    }

    private func showPicture(_ game: Game) {
        switch presentation {
        case .classic:
            if let picture = try? game.picture() {
                surface.show(picture)
            }
        case .native:
            if let picture = try? game.playArea(withText: false) {
                surface.show(picture)
            }
            let hud = game.hud()
            if hud != self.hud {
                self.hud = hud
            }
        }
        let status = game.status()
        if status != self.status {
            self.status = status
        }
        surface.hidesCursor = game.hidesCursor()
    }

    private func serveRequests(_ game: Game) {
        for request in game.takeRequests() {
            switch request {
            case .minimize:
                #if os(macOS)
                NSApplication.shared.keyWindow?.miniaturize(nil)
                #endif
            case .quit:
                quit()
            case .saveWorld(let name, let bytes):
                #if os(tvOS)
                _ = (name, bytes)
                #else
                worldFileName = name
                worldToSave = WorldDocument(data: bytes)
                #endif
            case .openWorld:
                openingWorld = true
            }
        }
    }

    func openWorld(_ url: URL) {
        let scoped = url.startAccessingSecurityScopedResource()
        defer {
            if scoped { url.stopAccessingSecurityScopedResource() }
        }
        if let bytes = try? Data(contentsOf: url) {
            game?.openWorld(bytes: bytes, timeMs: Self.now)
        }
    }

    func saveProfile(_ game: Game) {
        try? game.profileText().write(to: GameFiles.profileURL, atomically: true, encoding: .utf8)
        savedProfileChanges = game.profileChanges()
    }

    /// The end of the program: the game ends, and the options stay in the profile.
    func exit() {
        guard let game else { return }
        game.exit()
        saveProfile(game)
    }

    private func quit() {
        exit()
        #if os(macOS)
        NSApplication.shared.terminate(nil)
        #endif
    }

    // MARK: Input from the views

    /// A pointer event at a pixel of the picture that shows.
    func pointer(_ kind: PointerKind, x: Int32, y: Int32) {
        guard let game, let layout else { return }
        switch presentation {
        case .classic:
            game.pointer(kind: kind, x: x, y: y, timeMs: Self.now)
        case .native:
            game.pointer(
                kind: kind, x: x + layout.playLeft, y: y + layout.playTop, timeMs: Self.now)
        }
    }

    /// A key event with its W3C names. Returns whether the game uses the key.
    @discardableResult
    func key(code: String, key: String, down: Bool) -> Bool {
        game?.key(code: code, key: key, down: down, timeMs: Self.now) ?? false
    }

    func setActive(_ active: Bool) {
        guard let game else { return }
        if !active {
            game.releaseKeyboard(timeMs: Self.now)
        }
        game.setWindowActive(active: active, timeMs: Self.now)
    }

    func setMinimized(_ minimized: Bool) {
        game?.setMinimized(minimized: minimized)
    }

    /// A press and a release of a key, for a control of the app.
    func tap(code: String, key: String) {
        self.key(code: code, key: key, down: true)
        self.key(code: code, key: key, down: false)
    }

    /// The tile of an item, for the native controls.
    func itemImage(_ item: UInt16) -> CGImage? {
        if let image = itemImages[item] {
            return image
        }
        guard let picture = try? game?.itemPicture(item: item),
              let image = PictureSurface.image(from: picture)
        else {
            return nil
        }
        itemImages[item] = image
        return image
    }

    // MARK: Volume

    var maxVolume: UInt8 { game?.maxVolume() ?? 100 }

    func volume(_ control: VolumeControl) -> UInt8 {
        game?.volume(control: control) ?? 0
    }

    /// Sets a volume control; the step loop saves the profile, which keeps it.
    func setVolume(_ control: VolumeControl, _ percent: Int) {
        guard let game else { return }
        objectWillChange.send()
        game.setVolume(control: control, percent: UInt8(clamping: max(0, percent)))
    }

    /// The licenses of the data of other projects in the program.
    var notices: String { game?.notices() ?? "" }

    var synthesizerNames: [String] { game?.synthesizerNames() ?? [] }

    var synthesizer: String { game?.synthesizer() ?? "" }

    /// Selects the music synthesizer; the step loop saves the profile, which keeps it.
    func setSynthesizer(_ name: String) {
        guard let game else { return }
        objectWillChange.send()
        try? game.setSynthesizer(name: name)
    }

    func itemName(_ item: UInt16) -> String {
        game?.itemName(item: item) ?? ""
    }
}
