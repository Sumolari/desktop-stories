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
    /// The screen that shows when the app has no game files: tvOS has no file box, so a
    /// phone or a computer gives them through the file server of the app.
    private var missingFiles: MissingFilesView?
    private var missingShare: FileShare?
    private var missingTimer: Timer?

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
            CloudFiles.shared?.start { [weak self] changes in self?.cloudChanged(changes) }
        }
    }

    /// iCloud brought other game files: the screen without game files and Options show them.
    private func cloudChanged(_ changes: CloudFiles.Changes) {
        guard changes.game else { return }
        if missingFiles != nil {
            showMissingFiles(nil)
        }
        session?.gameFilesChanged()
    }

    // MARK: Start

    private func start() {
        guard let files = GameFiles.find(), let data = files.data, let program = files.program
        else {
            showMissingFiles(nil)
            return
        }
        do {
            let game = try Game(
                daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
            run(game, files: files, start: .goesOn)
        } catch {
            showMissingFiles(Texts.text("apple-files-cannot-read", String(describing: error)))
        }
    }

    private func run(_ game: Game, files: GameFiles, start: GameStart) {
        let session = GameSession(
            game: game, files: files, platform: .tvOs, touchScreen: false,
            finePointer: false, start: start)
        session.serveRequests = { [weak self] in self?.serveRequests() }
        hideMissingFiles()
        self.session = session
        gameView.session = session
        let (width, height) = gameView.drawableSize
        session.attach(layer: gameView.metalLayer, width: width, height: height)
        gameView.viewportChanged()
        startFrames()
    }

    /// Shows the address and the QR code of the file server, and the files that are there.
    /// Play starts the game when the game data and the program are there. `problem`: why
    /// the files that are there do not work.
    private func showMissingFiles(_ problem: String?) {
        let share = missingShare ?? FileShare(
            folders: GameFiles.shareFolders,
            language: String(Locale.preferredLanguages.first?.prefix(2) ?? "en"))
        missingShare = share
        let given = Self.givenFiles
        if missingFiles != nil, Palette.game != given.game {
            missingFiles?.removeFromSuperview()
            missingFiles = nil
        }
        Palette.game = given.game
        let screen = missingFiles ?? MissingFilesView()
        screen.frame = view.bounds
        screen.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        screen.onPlay = { [weak self] in self?.start() }
        screen.show(share: share, given: given, problem: problem)
        view.backgroundColor = .black
        view.addSubview(screen)
        missingFiles = screen
        // The remote moves the focus between the buttons of UIKit on this screen.
        controllerUserInteractionEnabled = true
        setNeedsFocusUpdate()
        missingTimer?.invalidate()
        missingTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            guard share.takeGameFilesChanged() else { return }
            self?.showMissingFiles(nil)
        }
    }

    /// The game files that the file server put in the folder of the app.
    private static var givenFiles: UiGameFiles {
        (GameFiles.find() ?? GameFiles(folder: GameFiles.storedFolder)).given
    }

    override var preferredFocusEnvironments: [UIFocusEnvironment] {
        if let missingFiles {
            return [missingFiles.play]
        }
        return super.preferredFocusEnvironments
    }

    private func hideMissingFiles() {
        missingTimer?.invalidate()
        missingTimer = nil
        missingShare?.stop()
        missingShare = nil
        missingFiles?.removeFromSuperview()
        missingFiles = nil
        controllerUserInteractionEnabled = false
    }

    /// Restart of Share files: the game in progress goes on with the game files that are
    /// there now. It runs after the frame that asked.
    private func restart() {
        DispatchQueue.main.async { [self] in
            endGame()
            start()
        }
    }

    /// New game with the other game: this game ends with its autosave. It runs after the frame
    /// that asked.
    private func playOtherGame(_ other: UiGame, start: GameStart) {
        DispatchQueue.main.async { [self] in
            do {
                let (game, files) = try GameFiles.otherGame(other)
                endGame()
                run(game, files: files, start: start)
            } catch {
                showProblem(Texts.text("apple-files-cannot-read", String(describing: error)))
            }
        }
    }

    private func endGame() {
        exit()
        session = nil
        gameView.session = nil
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
            session?.leave()
        }
    }

    func setBackground(_ background: Bool) {
        session?.setMinimized(background)
        if background {
            session?.saveProfile()
            session?.leave()
            CloudFiles.shared?.sync()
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

    /// The Rust UI serves the saves (the picker) and Share files itself.
    private func serveRequests() {
        guard let session else { return }
        for request in session.game.uiTakeRequests() {
            switch request {
            case .mute(let on):
                session.setMuted(on)
            case .gameFilesChanged:
                session.gameFilesChanged()
            case .playGame(let world):
                playOtherGame(world.game, start: .chosen(world))
            case .playSave(let save):
                playOtherGame(save.game, start: .save(save))
            case .restartGame:
                restart()
            case .setAppIcon(let name, _):
                AppIcon.use(name)
            case .openFile, .changeFiles, .exportSave, .sendLink, .openUrl, .fullscreen,
                 .copyText, .quit, .minimize:
                // The TV has no file box, share sheet, browser, windows or pasteboard, and an app does
                // not quit itself.
                break
            }
        }
    }
}

/// The screen with no game files (design A2 of the files screen, for the TV): the QR code of
/// the page of the file server, its address and its code at the left; the checklist of the
/// files that are there and Play at the right.
final class MissingFilesView: UIView {
    /// The player pressed Play.
    var onPlay: () -> Void = {}
    let play = GameButton(title: Texts.text("apple-files-play"), primary: true)

    private let qr = UIImageView()
    private let intro = UILabel()
    private let address = UILabel()
    private let code = UILabel()
    private let problem = UILabel()
    private let data = CheckRow(name: Texts.text("apple-files-data"))
    private let program = CheckRow(name: Texts.text("apple-files-program"))
    private let sounds = CheckRow(name: Texts.text("apple-files-sounds"))
    private let music = CheckRow(name: Texts.text("apple-files-music"))
    private let help = CheckRow(name: Texts.text("apple-files-help"))

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = Palette.background
        let title = UILabel()
        title.attributedText = gameTitle(
            Palette.game?.name ?? Texts.text("apple-files-title"))
        intro.numberOfLines = 0
        intro.font = Fonts.text(17)
        intro.textColor = Palette.secondary
        qr.layer.magnificationFilter = .nearest
        qr.contentMode = .scaleAspectFit
        address.font = Fonts.mono(18)
        address.textColor = Palette.gold
        address.textAlignment = .center
        code.font = Fonts.heading(30)
        code.textColor = Palette.gold
        code.textAlignment = .center
        problem.numberOfLines = 0
        problem.font = Fonts.text(15)
        problem.textColor = Palette.error
        play.addAction(UIAction { [weak self] _ in self?.onPlay() }, for: .primaryActionTriggered)

        let share = UIStackView(arrangedSubviews: [qr, address, code])
        share.axis = .vertical
        share.alignment = .center
        share.spacing = Sizes.of(14)
        let note = gameLabel(
            Texts.text("apple-files-optional-note"), Fonts.text(15), Palette.secondary)
        let list = UIStackView(arrangedSubviews: [
            data, Divider(), program, Divider(), sounds, Divider(), music, Divider(), help, note,
            problem, play,
        ])
        list.axis = .vertical
        list.setCustomSpacing(Sizes.of(12), after: help)
        list.setCustomSpacing(Sizes.of(12), after: note)
        list.setCustomSpacing(Sizes.of(20), after: problem)
        let body = UIStackView(arrangedSubviews: [share, list])
        body.spacing = Sizes.of(40)
        body.alignment = .top
        let column = UIStackView(arrangedSubviews: [title, intro, body])
        column.axis = .vertical
        column.spacing = Sizes.of(16)
        column.setCustomSpacing(Sizes.of(32), after: intro)
        column.translatesAutoresizingMaskIntoConstraints = false
        addSubview(column)
        NSLayoutConstraint.activate([
            column.centerXAnchor.constraint(equalTo: centerXAnchor),
            column.centerYAnchor.constraint(equalTo: centerYAnchor),
            column.widthAnchor.constraint(equalToConstant: 1500),
            qr.widthAnchor.constraint(equalToConstant: 380),
            qr.heightAnchor.constraint(equalToConstant: 380),
            share.widthAnchor.constraint(equalToConstant: 480),
        ])
    }

    required init?(coder: NSCoder) { nil }

    /// Shows the server (or why it does not run), the files that are there, and `problem`.
    func show(share: FileShare, given: UiGameFiles, problem: String?) {
        if let link = share.link(), let url = share.url(), let code = share.code() {
            intro.text = Texts.text("apple-tv-share-missing")
            qr.image = Self.picture(of: link)
            qr.isHidden = false
            address.text = url
            self.code.text = Texts.text("apple-tv-share-code", code)
        } else {
            intro.text = Texts.text("apple-tv-missing-files")
            qr.isHidden = true
            address.text = nil
            self.code.text = nil
        }
        data.show(given.data.map(CheckRow.State.file) ?? .needed)
        program.show(given.program.map(CheckRow.State.file) ?? .needed)
        sounds.show(given.sounds > 0 ? .count(Int(given.sounds)) : .optional)
        music.show(
            given.musicInSounds ? .inSounds : given.music > 0 ? .count(Int(given.music)) : .optional)
        help.show(given.help.map(CheckRow.State.file) ?? .optional)
        play.isEnabled = given.ready
        let reasons = [problem, share.error()].compactMap { $0 }
        self.problem.text = reasons.isEmpty ? nil : reasons.joined(separator: "\n")
        self.problem.isHidden = reasons.isEmpty
    }

    /// The QR code of `text` with a white border of 4 modules, one pixel for each module.
    private static func picture(of text: String) -> UIImage? {
        guard let code = qrCode(text: text) else { return nil }
        let quiet = 4
        let size = Int(code.size)
        let side = size + 2 * quiet
        var pixels = [UInt8](repeating: 255, count: side * side)
        for (index, dark) in code.dark.enumerated() where dark {
            pixels[(index / size + quiet) * side + index % size + quiet] = 0
        }
        guard let provider = CGDataProvider(data: Data(pixels) as CFData),
              let image = CGImage(
                width: side, height: side, bitsPerComponent: 8, bitsPerPixel: 8,
                bytesPerRow: side, space: CGColorSpaceCreateDeviceGray(),
                bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue),
                provider: provider, decode: nil, shouldInterpolate: false,
                intent: .defaultIntent)
        else { return nil }
        return UIImage(cgImage: image)
    }
}
