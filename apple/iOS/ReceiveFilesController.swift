import UIKit

/// The sheet that gets the game files from a computer on the same network: it runs the file
/// server of the app while it shows, with the link, the QR code, the address and the code of
/// its page.
final class ReceiveFilesController: UIViewController {
    /// The page got or deleted game files.
    var onChange: () -> Void = {}
    private var share: FileShare?
    private var timer: Timer?

    private let send = GameButton(title: Texts.text("apple-receive-send"), primary: true)
    private let sendNote = gameLabel(
        Texts.text("apple-receive-send-note"), Fonts.text(15), Palette.secondary)
    private let scan = gameLabel(
        Texts.text("apple-receive-scan"), Fonts.text(17), Palette.secondary)
    private let qr = UIImageView()
    private let address = UILabel()
    private let code = UILabel()
    private let problem = UILabel()
    private let data = CheckRow(name: Texts.text("apple-files-data"))
    private let line = Divider()
    private let program = CheckRow(name: Texts.text("apple-files-program"))
    private let choice = gameLabel(
        Texts.text("apple-files-choice-title"), Fonts.text(17, weight: 600), Palette.text)

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = Palette.background
        let title = UILabel()
        title.attributedText = gameTitle(Texts.text("apple-receive-title"))
        title.numberOfLines = 0
        send.addAction(UIAction { [weak self] _ in self?.sendLink() }, for: .primaryActionTriggered)
        qr.layer.magnificationFilter = .nearest
        qr.contentMode = .scaleAspectFit
        address.font = Fonts.mono(18)
        address.textColor = Palette.gold
        code.font = Fonts.heading(24)
        code.textColor = Palette.gold
        problem.font = Fonts.text(17)
        problem.textColor = Palette.error
        problem.numberOfLines = 0
        let page = UIStackView(arrangedSubviews: [qr, address, code])
        page.axis = .vertical
        page.alignment = .center
        page.spacing = 10
        let done = GameButton(title: Texts.text("apple-receive-done"), primary: false)
        done.addAction(
            UIAction { [weak self] _ in self?.dismiss(animated: true) },
            for: .primaryActionTriggered)

        let list = UIStackView(arrangedSubviews: [data, line, program, choice])
        list.axis = .vertical
        let column = UIStackView(arrangedSubviews: [
            title, gameLabel(Texts.text("apple-receive-intro"), Fonts.text(17), Palette.secondary),
            problem, send, sendNote, scan, page, list,
            gameLabel(Texts.text("apple-receive-note"), Fonts.text(15), Palette.secondary), done,
        ])
        column.axis = .vertical
        column.spacing = 16
        column.setCustomSpacing(8, after: title)
        column.setCustomSpacing(8, after: send)
        column.translatesAutoresizingMaskIntoConstraints = false
        let scroll = UIScrollView()
        scroll.alwaysBounceVertical = false
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.addSubview(column)
        view.addSubview(scroll)
        let content = scroll.contentLayoutGuide
        let readable = column.widthAnchor.constraint(equalToConstant: 480)
        readable.priority = .defaultHigh
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor),
            content.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
            column.centerXAnchor.constraint(equalTo: scroll.frameLayoutGuide.centerXAnchor),
            column.widthAnchor.constraint(
                lessThanOrEqualTo: scroll.frameLayoutGuide.widthAnchor, constant: -48),
            readable,
            column.topAnchor.constraint(equalTo: content.topAnchor, constant: 28),
            column.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -16),
            qr.widthAnchor.constraint(equalToConstant: 200),
            qr.heightAnchor.constraint(equalToConstant: 200),
        ])
        start()
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        if isBeingDismissed {
            stop()
        }
    }

    /// iOS closes the connections of an app in the background: the server stops there, and
    /// starts again, with a new code, when the app comes back.
    func setBackground(_ background: Bool) {
        if background {
            stop()
        } else if share == nil {
            start()
        }
    }

    /// Shows which needed files the app has now.
    func show(_ state: FilesState) {
        loadViewIfNeeded()
        let two = state.kind == .choice
        [data, line, program].forEach { $0.isHidden = two }
        choice.isHidden = !two
        data.show(.needed(state.given.data, in: state.given))
        program.show(.needed(state.given.program, in: state.given))
    }

    private func start() {
        let share = FileShare(
            folders: GameFiles.receiveFolders,
            language: Bundle.main.preferredLocalizations.first ?? "en")
        self.share = share
        UIApplication.shared.isIdleTimerDisabled = true
        let link = share.link()
        [send, sendNote, scan, qr, address, code].forEach { $0.isHidden = link == nil }
        qr.image = link.flatMap(qrPicture)
        address.text = share.url()
        code.text = share.code().map { Texts.text("apple-share-code", $0) }
        problem.text = share.error().map { Texts.text("apple-receive-failed", $0) }
        problem.isHidden = problem.text == nil
        timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            self?.takeChanges()
        }
    }

    private func stop() {
        guard share != nil else { return }
        timer?.invalidate()
        timer = nil
        takeChanges()
        share?.stop()
        share = nil
        UIApplication.shared.isIdleTimerDisabled = false
    }

    private func takeChanges() {
        if share?.takeGameFilesChanged() == true {
            onChange()
        }
    }

    private func sendLink() {
        guard let link = share?.link().flatMap(URL.init(string:)) else { return }
        let sheet = UIActivityViewController(activityItems: [link], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = send
        present(sheet, animated: true)
    }
}
