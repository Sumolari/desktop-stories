import AppKit
import CoreVideo
import ImageIO
import QuartzCore
import UniformTypeIdentifiers

/// The game in the window: it reads the game files and the profile, starts the Rust UI on
/// the view, runs a frame at each refresh of the screen, and serves the requests of the UI.
/// All its work is on the main thread, which the Rust UI needs.
final class GameHost: NSObject {
    let game: Game
    let view: GameView
    private var audio: AudioOutput?
    private let pads = PadPoller()
    private var savedProfileChanges: UInt64
    private var gpu = false
    private var cursor = UiCursor.arrow
    private var cursorHidden = false
    /// macOS 14 and later: a display link of the view, at the rate of its screen.
    private var displayLink: AnyObject?
    /// macOS 12 and 13: a display link of the screens, which calls on its own thread.
    private var cvDisplayLink: CVDisplayLink?
    /// The time of the last frame, to skip the calls of the CVDisplayLink that wait in the
    /// main queue while a frame runs.
    private var lastFrame = 0.0

    /// The clock of all game times, in milliseconds.
    static var now: Double { CACurrentMediaTime() * 1000 }

    init(game: Game, files: GameFiles, view: GameView) {
        self.game = game
        self.view = view
        let profile = (try? String(contentsOf: GameFiles.profileURL, encoding: .utf8)) ?? ""
        game.loadProfile(text: profile)
        savedProfileChanges = game.profileChanges()
        super.init()
        Self.addFiles(game: game, files: files)
        #if DEBUG
        let debug = true
        #else
        let debug = false
        #endif
        game.uiStart(platform: .macOs, touchScreen: false, finePointer: true, debug: debug)
        // The original starts a game in a new world at its start, without a key.
        try? game.startWorld()
        audio = AudioOutput(game: game)
        if audio == nil {
            print("audio: no output")
        }
        audio?.muted = Self.alwaysMuted
        view.host = self
    }

    /// Gives the game the sound, driver and help files of `files`.
    private static func addFiles(game: Game, files: GameFiles) {
        #if DEBUG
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
    }

    /// Connects the renderer to the view and starts the frames. Call it when the view is in
    /// a window (its screen scale is known).
    func start() {
        view.metalLayer.contentsScale = CGFloat(view.backingScale)
        let (width, height) = drawableSize()
        let layer = UInt64(UInt(bitPattern: Unmanaged.passUnretained(view.metalLayer).toOpaque()))
        do {
            let choice = try game.uiAttachMetalLayer(layer: layer, width: width, height: height)
            print("UI: GPU \(choice)")
            gpu = true
        } catch {
            print("UI: no GPU (\(error)); the CPU draws")
            game.uiUseCpu(reason: "\(error)")
        }
        viewChanged()
        startFrames()
        // The first file box of a process takes about half a second to make (measured
        // 2026-12-17: 504 ms, then 179 ms for each new one): the boxes are made one time,
        // after the first frames, and shown again at each Save and Open.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in
            self?.makeFileBoxes()
        }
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

    @objc private func linkFired() {
        step()
    }

    private func step() {
        let now = Self.now
        lastFrame = now
        pads.poll(game: game, timeMs: now)
        if game.uiFrame(timeMs: now) && !gpu, let frame = game.uiCpuFrame() {
            view.show(cpuFrame: frame, scale: game.uiFrameSize().scale)
        }
        updateCursor()
        serveRequests()
        if game.profileChanges() != savedProfileChanges {
            saveProfile()
        }
        for line in game.takeLog() {
            print(line)
        }
        #if DEBUG
        snapshotIfAsked(now: now)
        probeAudio(now: now)
        #endif
    }

    #if DEBUG
    private var started: Double?
    private var lastProbe = 0.0

    /// Debug builds: with `DA_AUDIO_PROBE`, logs the audio render calls and the loudest
    /// sample each 2 seconds.
    private func probeAudio(now: Double) {
        guard ProcessInfo.processInfo.environment["DA_AUDIO_PROBE"] != nil,
              now - lastProbe >= 2000, let audio
        else { return }
        lastProbe = now
        let probe = audio.takeProbe()
        print("audio: \(probe.calls) calls, peak \(probe.peak), muted \(audio.muted)")
    }
    private var snapshotDone = false

    /// Debug builds: with `DA_SNAPSHOT=<file.png>`, writes the frame to that file once,
    /// `DA_SNAPSHOT_DELAY` ms (default 4000) after the first frame. The terminal of the
    /// development Mac cannot take screenshots.
    private func snapshotIfAsked(now: Double) {
        let environment = ProcessInfo.processInfo.environment
        guard !snapshotDone, let path = environment["DA_SNAPSHOT"] else { return }
        let start = started ?? now
        started = start
        let delay = Double(environment["DA_SNAPSHOT_DELAY"] ?? "") ?? 4000
        guard now - start >= delay, let frame = game.uiSnapshot() else { return }
        snapshotDone = true
        let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue)
        guard let provider = CGDataProvider(data: Data(frame.rgba) as CFData),
              let image = CGImage(
                width: Int(frame.width), height: Int(frame.height), bitsPerComponent: 8,
                bitsPerPixel: 32, bytesPerRow: Int(frame.width) * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: info, provider: provider, decode: nil, shouldInterpolate: false,
                intent: .defaultIntent),
              let file = CGImageDestinationCreateWithURL(
                URL(fileURLWithPath: path) as CFURL, UTType.png.identifier as CFString, 1, nil)
        else { return }
        CGImageDestinationAddImage(file, image, nil)
        print(CGImageDestinationFinalize(file) ? "UI: snapshot \(path)" : "UI: no snapshot")
    }
    #endif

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
        case .arrow, .hidden: NSCursor.arrow.set()
        case .hand: NSCursor.pointingHand.set()
        case .grab: NSCursor.closedHand.set()
        case .notAllowed: NSCursor.operationNotAllowed.set()
        }
    }

    /// Debug builds: `DA_MUTED=1` or the argument `--muted` keeps the sound off for the
    /// whole run, for tests. The sound setting of the game does not change.
    #if DEBUG
    private static let alwaysMuted =
        ProcessInfo.processInfo.environment["DA_MUTED"] == "1"
        || ProcessInfo.processInfo.arguments.contains("--muted")
    #else
    private static let alwaysMuted = false
    #endif

    // MARK: Requests

    private func serveRequests() {
        for request in game.uiTakeRequests() {
            switch request {
            case .openFile:
                openWorld { [weak self] bytes in
                    self?.game.uiOpenFile(bytes: bytes, timeMs: Self.now)
                }
            case .saveFile(let name, let bytes):
                save(name: name, bytes: bytes)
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
                audio?.muted = on || Self.alwaysMuted
            case .classic:
                print("UI: the classic window is not in the macOS app yet")
            case .copyText(let text):
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            case .quit:
                NSApplication.shared.terminate(nil)
            }
        }
        for request in game.takeRequests() {
            switch request {
            case .minimize:
                view.window?.miniaturize(nil)
            case .quit:
                NSApplication.shared.terminate(nil)
            case .saveWorld(let name, let bytes):
                save(name: name, bytes: bytes)
            case .openWorld:
                openWorld { [weak self] bytes in
                    self?.game.openWorld(bytes: bytes, timeMs: Self.now)
                }
            }
        }
    }

    private var openBox: NSOpenPanel?
    private var saveBox: NSSavePanel?

    private func makeFileBoxes() {
        let world = UTType(filenameExtension: "wld", conformingTo: .data) ?? .data
        if openBox == nil {
            let box = NSOpenPanel()
            box.allowsMultipleSelection = false
            box.canChooseDirectories = false
            box.allowedContentTypes = [world]
            openBox = box
        }
        if saveBox == nil {
            let box = NSSavePanel()
            box.allowedContentTypes = [world]
            saveBox = box
        }
    }

    private func openWorld(_ done: @escaping (Data) -> Void) {
        guard let window = view.window else { return }
        makeFileBoxes()
        guard let box = openBox else { return }
        let resume = pauseForPanel()
        box.beginSheetModal(for: window) { response in
            resume()
            guard response == .OK, let url = box.url,
                  let bytes = try? Data(contentsOf: url)
            else { return }
            done(bytes)
        }
    }

    private func save(name: String, bytes: Data) {
        guard let window = view.window else { return }
        makeFileBoxes()
        guard let box = saveBox else { return }
        box.nameFieldStringValue = name
        let resume = pauseForPanel()
        box.beginSheetModal(for: window) { response in
            resume()
            guard response == .OK, let url = box.url else { return }
            try? bytes.write(to: url)
        }
    }

    /// The game pauses while a file box shows. The returned block ends that pause, but not
    /// a pause of the player from before the box.
    private func pauseForPanel() -> () -> Void {
        let wasPaused = game.uiPaused()
        menu(.pause)
        return { [weak self] in
            if !wasPaused {
                self?.menu(.resume)
            }
        }
    }

    // MARK: Menu

    /// An item of the menu of the app: it does what its button in Options does.
    func menu(_ command: UiMenuCommand) {
        game.uiMenu(command: command, timeMs: Self.now)
        serveRequests()
    }

    var paused: Bool { game.uiPaused() }

    /// Opens the help on a topic that the search of the Help menu found.
    func helpTopic(_ index: UInt32) {
        game.uiHelpTopic(index: index, timeMs: Self.now)
        serveRequests()
    }

    // MARK: App events

    /// The focus loss paused the game: the focus return ends that pause.
    private var pausedByFocusLoss = false

    /// A window without the focus pauses the game. When the window gets the focus again,
    /// the game goes on, but a pause from before the focus loss stays.
    func setActive(_ active: Bool) {
        if !active && !paused {
            menu(.pause)
            pausedByFocusLoss = paused
        } else if active && pausedByFocusLoss {
            pausedByFocusLoss = false
            menu(.resume)
        }
        game.uiFocus(active: active, timeMs: Self.now)
    }

    func setMinimized(_ minimized: Bool) {
        game.setMinimized(minimized: minimized)
    }

    private func saveProfile() {
        try? game.profileText().write(to: GameFiles.profileURL, atomically: true, encoding: .utf8)
        savedProfileChanges = game.profileChanges()
    }

    /// The end of the program: the game ends, and the options stay in the profile.
    func exit() {
        if let cvDisplayLink {
            CVDisplayLinkStop(cvDisplayLink)
        }
        audio?.stop()
        game.exit()
        saveProfile()
    }
}
