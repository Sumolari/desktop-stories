import GameController
import UIKit

/// The game on the TV: it reads the game files, starts the Rust UI on the game view, runs
/// a frame at each refresh of the screen, and serves the requests of the UI.
///
/// The Siri Remote and the gamepads go to the Rust UI as gamepads (`PadPoller`). A
/// `GCEventViewController` with `controllerUserInteractionEnabled` off keeps their events
/// away from UIKit: MENU then opens the pause menu of the game, and does not close the app
/// (decisions/input-siri-remote.md, layout A).
final class GameViewController: GCEventViewController {
    private let gameView = GameView()
    private var session: GameSession?
    private var displayLink: CADisplayLink?
    /// The text that shows when the app has no game files: tvOS has no file box, so only a
    /// debug build (with the files of `binary/`) can play.
    private var missingFiles: UILabel?

    override func loadView() {
        view = gameView
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        controllerUserInteractionEnabled = false
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if session == nil {
            start()
        }
    }

    // MARK: Start

    private func start() {
        guard let files = GameFiles.find(), let data = files.data, let program = files.program
        else {
            showMissingFiles(
                Texts.text("apple-tv-missing-files") + "\n\n" + Texts.text("apple-tv-no-file-picker"))
            return
        }
        do {
            let game = try Game(
                daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
            let session = GameSession(
                game: game, files: files, platform: .tvOs, touchScreen: false,
                finePointer: false, keepsGame: true)
            session.serveRequests = { [weak self] in self?.serveRequests() }
            self.session = session
            gameView.session = session
            let (width, height) = gameView.drawableSize
            session.attach(layer: gameView.metalLayer, width: width, height: height)
            gameView.viewportChanged()
            startFrames()
        } catch {
            showMissingFiles(Texts.text("apple-files-cannot-read", String(describing: error)))
        }
    }

    private func showMissingFiles(_ text: String) {
        let label = missingFiles ?? UILabel()
        label.text = text
        label.numberOfLines = 0
        label.textAlignment = .center
        label.textColor = .white
        label.frame = view.bounds.insetBy(dx: 80, dy: 60)
        view.backgroundColor = .black
        view.addSubview(label)
        missingFiles = label
    }

    // MARK: Frames

    private func startFrames() {
        let link = CADisplayLink(target: self, selector: #selector(step))
        let highest = Bench.maximumFrameRate ?? 60
        link.preferredFrameRateRange = CAFrameRateRange(
            minimum: min(30, highest), maximum: highest, preferred: highest)
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    @objc private func step() {
        guard let session else { return }
        let now = GameSession.now
        if let frame = session.frame(now: now) {
            gameView.show(cpuFrame: frame, scale: session.game.uiFrameSize().scale)
        }
        serveRequests()
        session.finishFrame(now: now)
    }

    // MARK: App events

    func setActive(_ active: Bool) {
        session?.setActive(active)
        if !active {
            session?.keepGame(now: GameSession.now, at: true)
        }
    }

    func setBackground(_ background: Bool) {
        session?.setMinimized(background)
        if background {
            session?.saveProfile()
            session?.keepGame(now: GameSession.now, at: true)
        }
    }

    func exit() {
        displayLink?.invalidate()
        displayLink = nil
        session?.exit()
    }

    // MARK: Keys of a hardware keyboard, and MENU of the remote

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let others = presses.filter { !key($0, down: true) }
        if !others.isEmpty {
            super.pressesBegan(others, with: event)
        }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let others = presses.filter { !key($0, down: false) }
        if !others.isEmpty {
            super.pressesEnded(others, with: event)
        }
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let others = presses.filter { !key($0, down: false) }
        if !others.isEmpty {
            super.pressesCancelled(others, with: event)
        }
    }

    private func key(_ press: UIPress, down: Bool) -> Bool {
        if press.type == .menu, let session {
            session.setRemoteMenu(down)
            return true
        }
        guard let session, let key = press.key,
              let code = KeyNames.code(hidUsage: key.keyCode.rawValue)
        else { return false }
        let flags = key.modifierFlags
        session.game.uiKey(
            code: code, key: KeyNames.key(code: code, characters: key.characters),
            down: down, repeat: false, shift: flags.contains(.shift),
            ctrl: flags.contains(.control), alt: flags.contains(.alternate),
            meta: flags.contains(.command), timeMs: GameSession.now)
        return true
    }

    // MARK: Requests

    /// tvOS has no file box: "Guardar Mundo" writes into the saves folder of the app, and
    /// "Abrir Mundo" opens the newest file of that folder.
    private static var savesFolder: URL {
        let folder = GameFiles.appSupport.appendingPathComponent("Saves", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    private func serveRequests() {
        guard let session else { return }
        for request in session.game.uiTakeRequests() {
            switch request {
            case .openFile:
                if let bytes = Self.newestSave() {
                    session.game.uiOpenFile(bytes: bytes, timeMs: GameSession.now)
                }
            case .saveFile(let name, let bytes):
                save(name: name, bytes: bytes)
            case .mute(let on):
                session.setMuted(on)
            case .changeFiles, .openUrl, .fullscreen, .copyText, .quit, .minimize:
                // The TV has no file box, browser, windows or pasteboard, and an app does
                // not quit itself.
                break
            }
        }
        for case .saveWorld(let name, let bytes) in session.game.takeRequests() {
            save(name: name, bytes: bytes)
        }
    }

    private func save(name: String, bytes: Data) {
        let url = Self.savesFolder.appendingPathComponent(name)
        do {
            try bytes.write(to: url, options: .atomic)
        } catch {
            print("save: not written (\(error))")
        }
    }

    private static func newestSave() -> Data? {
        let keys: [URLResourceKey] = [.contentModificationDateKey]
        let files = (try? FileManager.default.contentsOfDirectory(
            at: savesFolder, includingPropertiesForKeys: keys)) ?? []
        let newest = files.max { a, b in
            let date = { (url: URL) in
                (try? url.resourceValues(forKeys: Set(keys)).contentModificationDate) ?? .distantPast
            }
            return date(a) < date(b)
        }
        return newest.flatMap { try? Data(contentsOf: $0) }
    }
}
