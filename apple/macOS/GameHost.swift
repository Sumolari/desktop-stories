import AppKit
import CoreVideo
import QuartzCore
import UniformTypeIdentifiers

/// The game in the window: it starts the Rust UI on the view, runs a frame at each refresh
/// of the screen, and serves the requests of the UI. The parts of all Apple platforms are
/// in `GameSession`. All its work is on the main thread, which the Rust UI needs.
final class GameHost: NSObject {
    let session: GameSession
    let view: GameView
    /// The player wants to give other game files.
    var changeFiles: () -> Void = {}
    /// The player picked the other game in New game.
    var playGame: (UiGame, GameStart) -> Void = { _, _ in }
    private var cursor = UiCursor.arrow
    private var cursorHidden = false
    /// macOS 14 and later: a display link of the view, at the rate of its screen.
    private var displayLink: AnyObject?
    /// macOS 12 and 13: a display link of the screens, which calls on its own thread.
    private var cvDisplayLink: CVDisplayLink?
    /// The time of the last frame, to skip the calls of the CVDisplayLink that wait in the
    /// main queue while a frame runs.
    private var lastFrame = 0.0

    var game: Game { session.game }

    /// The clock of all game times, in milliseconds.
    static var now: Double { GameSession.now }

    init(game: Game, files: GameFiles, view: GameView, start: GameStart) {
        session = GameSession(
            game: game, files: files, platform: .macOs, touchScreen: false, finePointer: true,
            start: start)
        self.view = view
        super.init()
        session.serveRequests = { [weak self] in self?.serveRequests() }
        view.host = self
    }

    /// Connects the renderer to the view and starts the frames. Call it when the view is in
    /// a window (its screen scale is known).
    func start() {
        view.metalLayer.contentsScale = CGFloat(view.backingScale)
        let (width, height) = drawableSize()
        session.attach(layer: view.metalLayer, width: width, height: height)
        viewChanged()
        startFrames()
    }

    private func drawableSize() -> (UInt32, UInt32) {
        let scale = view.backingScale
        return (
            UInt32(max(1, (Double(view.bounds.width) * scale).rounded())),
            UInt32(max(1, (Double(view.bounds.height) * scale).rounded()))
        )
    }

    /// The size, the screen scale or the safe area of the view changed.
    func viewChanged() {
        let insets = view.safeAreaInsets
        game.uiSetViewport(
            width: Double(view.bounds.width), height: Double(view.bounds.height),
            scale: view.backingScale, top: Double(insets.top), right: Double(insets.right),
            bottom: Double(insets.bottom), left: Double(insets.left), touch: false)
    }

    // MARK: Frames

    private func startFrames() {
        if Playtest.folder != nil {
            startFramesWithoutDisplay()
        }
        if #available(macOS 14.0, *) {
            let link = view.displayLink(target: self, selector: #selector(linkFired))
            link.add(to: .main, forMode: .common)
            displayLink = link
            return
        }
        var link: CVDisplayLink?
        CVDisplayLinkCreateWithActiveCGDisplays(&link)
        guard let link else { return }
        CVDisplayLinkSetOutputHandler(link) { [weak self] _, _, _, _, _ in
            DispatchQueue.main.async {
                guard let self, Self.now - self.lastFrame > 2 else { return }
                self.step()
            }
            return kCVReturnSuccess
        }
        cvDisplayLink = link
        CVDisplayLinkStart(link)
    }

    /// The play test goes on when the display sends no frames, for example when the screen
    /// is locked.
    private func startFramesWithoutDisplay() {
        let timer = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in
            guard let self, Self.now - self.lastFrame > 500 else { return }
            self.step()
        }
        RunLoop.main.add(timer, forMode: .common)
    }

    @objc private func linkFired() {
        step()
    }

    private func step() {
        let now = Self.now
        lastFrame = now
        if let frame = session.frame(now: now) {
            view.show(cpuFrame: frame, scale: game.uiFrameSize().scale)
        }
        updateCursor()
        serveRequests()
        session.finishFrame(now: now)
        if game.playtestOver() {
            NSApplication.shared.terminate(nil)
        }
    }

    private func updateCursor() {
        let cursor = game.uiCursor()
        guard cursor != self.cursor else { return }
        self.cursor = cursor
        let hide = cursor == .hidden
        if hide != cursorHidden {
            cursorHidden = hide
            if hide { NSCursor.hide() } else { NSCursor.unhide() }
        }
        switch cursor {
        case .arrow, .hidden: view.cursor = .arrow
        case .hand: view.cursor = .pointingHand
        case .grab: view.cursor = .closedHand
        case .notAllowed: view.cursor = .operationNotAllowed
        }
    }

    // MARK: Requests

    private func serveRequests() {
        for request in game.uiTakeRequests() {
            switch request {
            case .openFile:
                openWorld { [weak self] bytes in
                    self?.game.uiOpenFile(bytes: bytes, timeMs: Self.now)
                }
            case .changeFiles:
                changeFiles()
            case .gameFilesChanged:
                session.gameFilesChanged()
            case .playGame(let world):
                playGame(world.game, .chosen(world))
            case .playSave(let save):
                playGame(save.game, .save(save))
            case .restartGame, .sendLink:
                // Only Share files of tvOS and iOS asks for them.
                break
            case .exportSave(let name, _):
                let save = GameFiles.savesFolder.appendingPathComponent(name)
                NSWorkspace.shared.activateFileViewerSelecting([save])
            case .openUrl(let url):
                if let url = URL(string: url) {
                    NSWorkspace.shared.open(url)
                }
            case .fullscreen(let on):
                if let window = view.window,
                   window.styleMask.contains(.fullScreen) != on {
                    window.toggleFullScreen(nil)
                }
            case .mute(let on):
                session.setMuted(on)
            case .copyText(let text):
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            case .setAppIcon(let name, let png):
                NSApplication.shared.applicationIconImage = name == nil ? nil : dockIcon(png)
            case .quit:
                NSApplication.shared.terminate(nil)
            case .minimize:
                view.window?.miniaturize(nil)
            }
        }
    }

    /// The picture of an app icon with the margin of the macOS icons: 100 px of 1024.
    private func dockIcon(_ png: Data) -> NSImage? {
        guard let picture = NSImage(data: png) else { return nil }
        return NSImage(size: NSSize(width: 256, height: 256), flipped: false) { place in
            let margin = place.width * 100 / 1024
            picture.draw(in: place.insetBy(dx: margin, dy: margin))
            return true
        }
    }

    /// The file box, made at the first Open and shown again at each one. The first file box of
    /// a process takes about half a second to make (measured 2026-12-17: 504 ms, then 179 ms
    /// for each new one); made in play, it stopped the frames for 390 ms (2026-12-25).
    private var openBox: NSOpenPanel?

    private func makeFileBoxes() {
        let world = UTType(filenameExtension: "wld", conformingTo: .data) ?? .data
        if openBox == nil {
            let box = NSOpenPanel()
            box.allowsMultipleSelection = false
            box.canChooseDirectories = false
            box.allowedContentTypes = [world]
            openBox = box
        }
    }

    private func openWorld(_ done: @escaping (Data) -> Void) {
        guard let window = view.window else { return }
        makeFileBoxes()
        guard let box = openBox else { return }
        let resume = session.pauseForPanel()
        box.beginSheetModal(for: window) { response in
            resume()
            guard response == .OK, let url = box.url,
                  let bytes = try? Data(contentsOf: url)
            else { return }
            done(bytes)
        }
    }

    // MARK: Menu

    /// An item of the menu of the app: it does what its button in Options does.
    func menu(_ command: UiMenuCommand) { session.menu(command) }
    var paused: Bool { session.paused }
    /// Opens the help on a topic that the search of the Help menu found.
    func helpTopic(_ index: UInt32) { session.helpTopic(index) }
    /// A window without the focus pauses the game (see `GameSession.setActive`).
    func setActive(_ active: Bool) { session.setActive(active) }
    func setMinimized(_ minimized: Bool) { session.setMinimized(minimized) }

    /// The end of the program, or of the game when the player changed the files: the options
    /// stay in the profile.
    func exit() {
        if #available(macOS 14.0, *) {
            (displayLink as? CADisplayLink)?.invalidate()
        }
        if cursorHidden {
            NSCursor.unhide()
        }
        if let cvDisplayLink {
            CVDisplayLinkStop(cvDisplayLink)
        }
        session.exit()
    }
}
