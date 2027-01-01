import GameController
import UIKit
import UniformTypeIdentifiers

/// The game on the screen: it reads the game files, starts the Rust UI on the game view,
/// runs a frame at each refresh of the screen, gives it the keys, and serves the requests
/// of the UI. The Rust UI draws everything; UIKit shows only the file boxes and the alerts
/// (answer 54 of `docs/ui-rework/decisions/answers-2026-12-10.md`).
final class GameViewController: UIViewController, UIDocumentPickerDelegate {
    private let gameView = GameView()
    private var session: GameSession?
    private var displayLink: CADisplayLink?
    /// The full screen that asks for the game files, while they are not there or while the
    /// player changes them.
    private var filesView: FilesView?
    /// The sheet that gets the files from a computer, over the files screen.
    private weak var receiveFiles: ReceiveFilesController?
    /// The game that takes the keys and the commands: none behind the files screen.
    private var activeSession: GameSession? { filesView == nil ? session : nil }
    /// What to do with the files of the open file box, and when the player cancels it.
    private var picked: (([URL]) -> Void)?
    private var cancelled: (() -> Void)?

    override func loadView() {
        view = gameView
    }

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    /// A swipe from an edge goes to the game first, and to the system on a second swipe.
    /// On an iPad the top edge stays with the system: one swipe down shows the menu bar.
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge {
        traitCollection.userInterfaceIdiom == .pad ? [.left, .bottom, .right] : .all
    }
    override var canBecomeFirstResponder: Bool { true }

    override func viewDidLoad() {
        super.viewDidLoad()
        ExternalDisplay.shared.onChange = { [weak self] in self?.followExternalDisplay() }
        ExternalDisplay.register(on: self)
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        becomeFirstResponder()
        if session == nil && filesView == nil {
            start()
            CloudFiles.shared?.start { [weak self] changes in self?.cloudChanged(changes) }
        }
    }

    /// iCloud brought other game files: the files screen of the first start and Options show
    /// them.
    private func cloudChanged(_ changes: CloudFiles.Changes) {
        guard changes.game else { return }
        if session == nil, filesView != nil {
            showFiles()
        }
        session?.gameFilesChanged()
    }

    // MARK: Start

    /// Reads the game files and starts the game, or asks for the files.
    private func start() {
        guard let files = GameFiles.find(), let data = files.data, let program = files.program
        else {
            showFiles()
            return
        }
        do {
            let game = try Game(
                daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
            run(game, files: files, start: .goesOn)
            watchKeyboardsAndPointers()
        } catch {
            showFiles(error: Texts.text("apple-files-cannot-read", String(describing: error)))
        }
    }

    private func run(_ game: Game, files: GameFiles, start: GameStart) {
        let session = GameSession(
            game: game, files: files, platform: .ios, touchScreen: true,
            finePointer: Self.hasKeyboardOrPointer, start: start)
        session.serveRequests = { [weak self] in self?.serveRequests() }
        self.session = session
        gameView.session = session
        let (width, height) = gameView.drawableSize
        session.attach(layer: gameView.metalLayer, width: width, height: height)
        gameView.viewportChanged()
        drawnDisplay = nil
        followExternalDisplay()
        closeFiles()
        startFrames()
    }

    private func closeFiles() {
        filesView?.removeFromSuperview()
        filesView = nil
        GameFiles.removeNewFiles()
    }

    /// The player wants to give other game files: the game waits behind the files screen.
    private func changeFiles() {
        guard filesView == nil, let resume = session?.pauseForPanel() else { return }
        displayLink?.isPaused = true
        GameFiles.removeNewFiles()
        showFiles()
        filesView?.onPlay = { [weak self] in self?.playNewFiles() }
        filesView?.onCancel = { [weak self] in
            self?.closeFiles()
            self?.displayLink?.isPaused = false
            resume()
        }
    }

    /// Ends the game and starts a new one with the new files, when the game can use them.
    private func playNewFiles() {
        let new = GameFiles(folder: GameFiles.newFolder)
        guard let data = new.data, let program = new.program else { return }
        let game: Game
        do {
            game = try Game(
                daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
            try GameFiles.useNewFiles()
        } catch {
            showFiles(error: Texts.text("apple-files-cannot-read", String(describing: error)))
            return
        }
        exit()
        session = nil
        run(game, files: GameFiles.find() ?? new, start: .newWorld)
    }

    /// New game with the other game: this game ends with its autosave. It runs after the frame
    /// that asked.
    private func playOtherGame(_ other: UiGame, start: GameStart) {
        DispatchQueue.main.async { [self] in
            do {
                let (game, files) = try GameFiles.otherGame(other)
                exit()
                session = nil
                run(game, files: files, start: start)
            } catch {
                showProblem(Texts.text("apple-files-cannot-read", String(describing: error)))
            }
        }
    }

    /// Starts the first game with the files that the player gave, or that iCloud brought.
    private func playFirstFiles() {
        do {
            if GameFiles(folder: GameFiles.newFolder).given.ready {
                try GameFiles.useNewFiles()
            }
            start()
        } catch {
            showFiles(error: Texts.text("apple-files-cannot-read", String(describing: error)))
        }
    }

    /// The files of the original game are not in the app: the player gives them once (a
    /// drop on the files screen, or the file box), and the app keeps a copy.
    private func showFiles(error: String? = nil, stored: GameFiles.Stored = .init()) {
        let state = FilesState(
            given: (session == nil ? GameFiles.shown : GameFiles(folder: GameFiles.newFolder)).given, stored: stored, error: error)
        if filesView == nil || Palette.game != state.game || filesView?.kind != state.kind {
            Palette.game = state.game
            let old = filesView
            let files = FilesView(changes: session != nil, state: state)
            files.onFiles = { [weak self] urls, game in self?.gave(urls, chosen: game) }
            files.onChoose = { [weak self] in self?.chooseFiles() }
            files.onReceive = { [weak self] in self?.receiveFromComputer() }
            files.onPlay = old?.onPlay ?? { [weak self] in self?.playFirstFiles() }
            files.onCancel = old?.onCancel ?? {}
            files.frame = view.bounds
            files.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            old?.removeFromSuperview()
            view.addSubview(files)
            filesView = files
        }
        filesView?.show(state)
        receiveFiles?.show(state)
    }

    /// Runs the file server in a sheet: the files that a computer sends go to the files
    /// screen as those that the player chooses.
    private func receiveFromComputer() {
        let sheet = ReceiveFilesController()
        sheet.onChange = { [weak self] in self?.showFiles(stored: GameFiles.storeReceived()) }
        present(sheet, animated: true)
        receiveFiles = sheet
        showFiles()
    }

    /// The app keeps the game files in `urls`, and the checklist shows them. Play starts the
    /// game.
    private func gave(_ urls: [URL], chosen: UiGame? = nil) {
        let stored = GameFiles.store(urls, chosen: chosen)
        showFiles(error: stored.problem, stored: stored)
    }

    /// The file box, for files and folders. The files stay in place (a folder cannot be
    /// copied), and `GameFiles.store` copies the game files in them. A cancel goes back to
    /// the files screen.
    private func chooseFiles() {
        pick(types: GameFiles.contentTypes + [.folder], many: true, asCopy: false, done: {
            [weak self] urls in
            self?.gave(urls)
        }, cancel: {})
    }

    // MARK: Keyboard, mouse and trackpad

    /// A keyboard, a mouse or a trackpad is connected (an iPad with a Magic Keyboard): the
    /// UI then starts with the keyboard prompts and not the touch controls, also in a small
    /// window. The first touch gives the touch controls again.
    private static var hasKeyboardOrPointer: Bool {
        GCKeyboard.coalesced != nil || GCMouse.current != nil
    }

    /// The Game Controller framework finds a keyboard or a mouse some time after the start:
    /// the UI hears of one that comes later (until the first input, see `uiSetPointers`).
    private func watchKeyboardsAndPointers() {
        for name in [Notification.Name.GCKeyboardDidConnect, .GCMouseDidConnect] {
            NotificationCenter.default.addObserver(
                forName: name, object: nil, queue: .main
            ) { [weak self] _ in
                self?.session?.game.uiSetPointers(touchScreen: true, finePointer: true)
            }
        }
    }

    // MARK: Frames

    /// The display whose layer the Rust UI draws on.
    private weak var drawnDisplay: ExternalView?

    /// Gives the external display to the Rust UI, or its new size, or its end. The game
    /// pauses when the display with the full UI goes.
    private func followExternalDisplay() {
        guard let session else { return }
        guard let display = ExternalDisplay.shared.view else {
            drawnDisplay = nil
            if session.game.uiDetachExternal() {
                session.menu(.pause)
            }
            return
        }
        let (width, height) = display.drawableSize
        if display === drawnDisplay {
            session.game.uiResizeExternal(width: width, height: height)
        } else if session.attachExternal(layer: display.metalLayer, width: width, height: height) {
            drawnDisplay = display
        } else {
            ExternalDisplay.shared.mirrorDevice()
        }
    }

    /// The refresh rate of the screen with the full UI, up to 120 Hz on a ProMotion screen,
    /// as the web page. Debug builds: `--fps 60` sets a lower highest rate, for the benchmark.
    private func setFrameRate(_ link: CADisplayLink) {
        let onDisplay = session?.game.uiOnExternalDisplay() ?? false
        let screen = onDisplay ? ExternalDisplay.shared.maximumFrameRate : nil
        let highest = min(Bench.maximumFrameRate ?? 120, screen ?? 120)
        guard link.preferredFrameRateRange.maximum != highest else { return }
        link.preferredFrameRateRange = CAFrameRateRange(
            minimum: min(30, highest), maximum: highest, preferred: highest)
    }

    private func startFrames() {
        let link = CADisplayLink(target: self, selector: #selector(step))
        setFrameRate(link)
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
        displayLink.map(setFrameRate)
    }

    // MARK: App events

    /// An app in the background or behind another app pauses the game (see
    /// `GameSession.setActive`).
    func setActive(_ active: Bool) {
        session?.setActive(active)
        if !active {
            leave()
        }
    }

    func setBackground(_ background: Bool) {
        session?.setMinimized(background)
        receiveFiles?.setBackground(background)
        if background {
            session?.saveProfile()
            leave()
            syncCloudInBackground()
        }
    }

    /// The last saves go to iCloud: the background task asks for the time.
    private func syncCloudInBackground() {
        guard let cloud = CloudFiles.shared else { return }
        let task = UIApplication.shared.beginBackgroundTask(withName: "iCloud sync")
        cloud.sync {
            if task != .invalid {
                UIApplication.shared.endBackgroundTask(task)
            }
        }
    }

    /// Writes the autosave now. iOS can stop the app soon after it leaves the screen: the
    /// background task asks for the time to finish the write.
    private func leave() {
        guard let session else { return }
        let task = UIApplication.shared.beginBackgroundTask(withName: "Keep the game")
        session.leave()
        if task != .invalid {
            UIApplication.shared.endBackgroundTask(task)
        }
    }

    /// The end of the program: the game ends, and the options stay in the profile.
    func exit() {
        displayLink?.invalidate()
        displayLink = nil
        session?.exit()
    }

    // MARK: Keys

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

    /// Gives a key of a hardware keyboard to the game. Returns false for a press that is
    /// not a known key.
    private func key(_ press: UIPress, down: Bool) -> Bool {
        guard let session = activeSession, let key = press.key,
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

    /// ⌘V of a hardware keyboard: the seed field of New game takes the digits of the text.
    override func paste(_ sender: Any?) {
        if let text = UIPasteboard.general.string {
            activeSession?.game.uiTextEntered(text: text)
        }
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        switch action {
        case #selector(paste(_:)):
            return activeSession != nil && UIPasteboard.general.hasStrings
        case #selector(pauseGame(_:)):
            return activeSession.map { !$0.paused } ?? false
        case #selector(resumeGame(_:)):
            return activeSession?.paused ?? false
        case #selector(newGame(_:)), #selector(openGame(_:)), #selector(saveGame(_:)),
             #selector(showOptions(_:)), #selector(showHelp(_:)), #selector(showAbout(_:)):
            return activeSession != nil
        default:
            return super.canPerformAction(action, withSender: sender)
        }
    }

    // MARK: Menu bar (iPad; the same commands as the macOS menus, see `AppDelegate.buildMenu`)

    @objc func newGame(_ sender: Any?) { session?.menu(.newGame) }
    @objc func openGame(_ sender: Any?) { session?.menu(.open) }
    @objc func saveGame(_ sender: Any?) { session?.menu(.save) }
    @objc func pauseGame(_ sender: Any?) { session?.menu(.pause) }
    @objc func resumeGame(_ sender: Any?) { session?.menu(.resume) }
    @objc func showOptions(_ sender: Any?) { session?.menu(.options) }
    @objc func showHelp(_ sender: Any?) { session?.menu(.help) }
    @objc func showAbout(_ sender: Any?) { session?.menu(.about) }

    // MARK: Requests

    private func serveRequests() {
        guard let session else { return }
        for request in session.game.uiTakeRequests() {
            switch request {
            case .openFile:
                openWorld { session.game.uiOpenFile(bytes: $0, timeMs: GameSession.now) }
            case .changeFiles:
                changeFiles()
            case .exportSave(let name, let bytes):
                share(name: name, bytes: bytes)
            case .sendLink(let link):
                if let url = URL(string: link) {
                    showShareSheet(for: url, done: session.pauseForPanel())
                }
            case .gameFilesChanged:
                session.gameFilesChanged()
            case .playGame(let world):
                playOtherGame(world.game, start: .chosen(world))
            case .playSave(let save):
                playOtherGame(save.game, start: .save(save))
            case .restartGame:
                // Only Share files of tvOS asks for it.
                break
            case .openUrl(let url):
                if let url = URL(string: url) {
                    UIApplication.shared.open(url)
                }
            case .fullscreen:
                // The app always fills the screen or its window.
                break
            case .mute(let on):
                session.setMuted(on)
            case .copyText(let text):
                UIPasteboard.general.string = text
            case .setAppIcon(let name, _):
                AppIcon.use(name)
            case .quit, .minimize:
                // The UI does not send these on iOS: an iOS app does not quit or minimize
                // itself.
                break
            }
        }
    }

    private static let world = UTType(filenameExtension: "wld", conformingTo: .data) ?? .data

    private func openWorld(_ done: @escaping (Data) -> Void) {
        guard let resume = session?.pauseForPanel() else { return }
        pick(types: [Self.world], many: false, done: { urls in
            resume()
            if let url = urls.first, let bytes = try? Data(contentsOf: url) {
                done(bytes)
            }
        }, cancel: resume)
    }

    /// Writes the file in the temporary folder, and shows the share sheet for it.
    private func share(name: String, bytes: Data) {
        guard let resume = session?.pauseForPanel() else { return }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(name)
        do {
            try bytes.write(to: url)
        } catch {
            resume()
            return
        }
        showShareSheet(for: url, done: resume)
    }

    private func showShareSheet(for url: URL, done: @escaping () -> Void) {
        let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        sheet.completionWithItemsHandler = { _, _, _, _ in done() }
        // An iPad shows the sheet as a popover, which must have a place.
        if let popover = sheet.popoverPresentationController {
            popover.sourceView = view
            popover.sourceRect = CGRect(x: view.bounds.midX, y: view.bounds.midY, width: 0, height: 0)
            popover.permittedArrowDirections = []
        }
        present(sheet, animated: true)
    }

    /// Shows an open file box. With `asCopy`, the app gets its own copies of the files,
    /// which it can read without a security scope.
    private func pick(types: [UTType], many: Bool, asCopy: Bool = true,
                      done: @escaping ([URL]) -> Void, cancel: @escaping () -> Void) {
        let box = UIDocumentPickerViewController(forOpeningContentTypes: types, asCopy: asCopy)
        box.allowsMultipleSelection = many
        show(box, done: done, cancel: cancel)
    }

    private func show(_ box: UIDocumentPickerViewController,
                      done: @escaping ([URL]) -> Void, cancel: @escaping () -> Void) {
        box.delegate = self
        picked = done
        cancelled = cancel
        present(box, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController,
                        didPickDocumentsAt urls: [URL]) {
        let done = picked
        picked = nil
        cancelled = nil
        done?(urls)
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        let cancel = cancelled
        picked = nil
        cancelled = nil
        cancel?()
    }
}
