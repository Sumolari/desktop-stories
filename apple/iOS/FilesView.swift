import UIKit
import UniformTypeIdentifiers

/// The full screen that asks for the files of the original game (design A2 of the files
/// screen): a drop place that also opens the file box, a checklist of the files that the
/// player gave, and Play, which starts the game when both needed files are there. The
/// whole screen takes dropped files and folders (for example from the Files app in Split
/// View); the app keeps only the game files.
final class FilesView: UIView, UIDropInteractionDelegate {
    /// The player dropped these files or folders, or chose one of the two games in them.
    var onFiles: ([URL], UiGame?) -> Void = { _, _ in }
    /// The player tapped the drop place.
    var onChoose: () -> Void = {}
    /// The player wants to get the files from a computer.
    var onReceive: () -> Void = {}
    /// The player tapped Play.
    var onPlay: () -> Void = {}
    /// The player tapped Cancel.
    var onCancel: () -> Void = {}
    let kind: FilesState.Kind
    private let notes = UIStackView()
    private let drop: DropPlace
    private let data = CheckRow(name: Texts.text("apple-files-data"))
    private let program = CheckRow(name: Texts.text("apple-files-program"))
    private let sounds = CheckRow(name: Texts.text("apple-files-sounds"))
    private let music = CheckRow(name: Texts.text("apple-files-music"))
    private let help = CheckRow(name: Texts.text("apple-files-help"))
    private let note = gameLabel(
        Texts.text("apple-files-optional-note"), Fonts.text(15), Palette.secondary)
    private let message = UILabel()
    private let play = GameButton(title: Texts.text("apple-files-play"), primary: true)

    /// `changes`: a game runs with other files, and the player gives a new set (with Cancel).
    init(changes: Bool, state: FilesState) {
        kind = state.kind
        drop = DropPlace(kind: state.kind)
        super.init(frame: .zero)
        backgroundColor = Palette.background
        addInteraction(UIDropInteraction(delegate: self))

        let words = state.header(changes: changes, intro: Texts.text("apple-files-intro-device"))
        let title = UILabel()
        title.attributedText = gameTitle(
            words.title, color: kind == .mixed ? Palette.error : Palette.title)
        title.numberOfLines = 0
        let text = gameLabel(words.text, Fonts.text(17), Palette.secondary)
        // A plain UIControl sends no .primaryActionTriggered for a touch.
        drop.addAction(UIAction { [weak self] _ in self?.onChoose() }, for: .touchUpInside)
        let receive = GameButton(title: Texts.text("apple-files-receive"), primary: false)
        receive.addAction(
            UIAction { [weak self] _ in self?.onReceive() }, for: .primaryActionTriggered)
        let ways = UIStackView(arrangedSubviews: [drop, receive])
        ways.axis = .vertical
        ways.spacing = 12
        message.font = Fonts.text(15)
        message.textColor = Palette.error
        message.numberOfLines = 0
        play.addAction(UIAction { [weak self] _ in self?.onPlay() }, for: .primaryActionTriggered)

        let header = UIStackView(arrangedSubviews: [title, text])
        header.axis = .vertical
        header.spacing = 8
        let rows: [UIView] = [data, Divider(), program, Divider(), sounds, Divider(), music, Divider(), help]
        let list = UIStackView(arrangedSubviews: rows + [note])
        list.axis = .vertical
        list.setCustomSpacing(12, after: help)
        let cards = state.stored.choice.map { given in
            GameCard(given: given) { [weak self] in self?.onFiles(state.stored.waiting, given.game) }
        }
        let (first, second): (UIView, UIView) = kind == .choice ? (cards[0], cards[1]) : (ways, list)
        body.addArrangedSubview(first)
        body.addArrangedSubview(middle)
        body.addArrangedSubview(second)
        notes.axis = .vertical
        notes.spacing = 8
        notes.alignment = .leading
        body.spacing = 0
        body.alignment = .fill
        actions.addArrangedSubview(actionsSpace)
        if changes {
            let cancel = GameButton(title: Texts.text("apple-files-cancel"), primary: false)
            cancel.addAction(
                UIAction { [weak self] _ in self?.onCancel() }, for: .primaryActionTriggered)
            cancel.widthAnchor.constraint(
                equalToConstant: cancel.intrinsicContentSize.width + 44).isActive = true
            actions.addArrangedSubview(cancel)
            actions.setCustomSpacing(10, after: cancel)
        }
        let change = GameButton(title: Texts.text("apple-files-change-folder"), primary: false)
        change.addAction(
            UIAction { [weak self] _ in self?.onChoose() }, for: .primaryActionTriggered)
        change.widthAnchor.constraint(
            greaterThanOrEqualToConstant: change.intrinsicContentSize.width + 44).isActive = true
        actions.addArrangedSubview(kind == .choice ? change : play)
        let column = UIStackView(arrangedSubviews: [
            above, header, spaces[0], body, spaces[1], notes, message, actions, below,
        ])
        column.axis = .vertical
        column.setCustomSpacing(12, after: message)
        column.setCustomSpacing(12, after: notes)
        column.translatesAutoresizingMaskIntoConstraints = false
        let scroll = UIScrollView()
        scroll.alwaysBounceVertical = false
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.addSubview(column)
        addSubview(scroll)
        let content = scroll.contentLayoutGuide
        let frame = scroll.frameLayoutGuide
        readable = column.widthAnchor.constraint(equalToConstant: 560)
        readable.priority = .defaultHigh
        let fill = content.heightAnchor.constraint(equalTo: frame.heightAnchor)
        fill.priority = .defaultLow
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: safeAreaLayoutGuide.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: safeAreaLayoutGuide.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: safeAreaLayoutGuide.trailingAnchor),
            // In the middle of the screen, from the top to the bottom of the screen; it
            // scrolls when it is higher than the screen.
            column.centerXAnchor.constraint(equalTo: frame.centerXAnchor),
            column.widthAnchor.constraint(lessThanOrEqualTo: frame.widthAnchor, constant: -48),
            readable,
            column.topAnchor.constraint(equalTo: content.topAnchor, constant: 24),
            column.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -16),
            content.heightAnchor.constraint(greaterThanOrEqualTo: frame.heightAnchor),
            fill,
            content.widthAnchor.constraint(equalTo: frame.widthAnchor),
            above.heightAnchor.constraint(equalTo: below.heightAnchor),
        ])
        for space in spaces + [middle] {
            space.heightAnchor.constraint(greaterThanOrEqualToConstant: 20).isActive = true
        }
        phoneLayout = (kind == .choice ? [] : [
            drop.heightAnchor.constraint(equalToConstant: 190),
        ]) + [
            spaces[1].heightAnchor.constraint(equalTo: spaces[0].heightAnchor),
            middle.heightAnchor.constraint(equalTo: spaces[0].heightAnchor),
        ]
        wideLayout = [
            first.heightAnchor.constraint(equalTo: second.heightAnchor),
            first.widthAnchor.constraint(equalTo: second.widthAnchor),
            spaces[0].heightAnchor.constraint(equalToConstant: 24),
            spaces[1].heightAnchor.constraint(equalToConstant: 24),
            play.widthAnchor.constraint(equalToConstant: 200),
        ]
        setWide(false)
    }

    // MARK: Layout

    /// The phone layout: one column, the header at the top, Play at the bottom, and equal
    /// spaces between them. The wide layout (iPad, a large window): the desktop layout of
    /// design A2 in the middle of the screen, the drop place beside the checklist, and Play
    /// at the right.
    private static func isWide(_ size: CGSize) -> Bool { size.width >= 700 && size.height >= 560 }

    private let body = UIStackView()
    /// The space between the drop place and the checklist: vertical in the phone layout.
    private let middle = UIView()
    private let spaces = [UIView(), UIView()]
    /// The spaces above and below the content, which put it in the middle of a wide screen.
    private let above = UIView()
    private let below = UIView()
    private let actions = UIStackView()
    private let actionsSpace = UIView()
    /// The width of the content: 560 points, or 680 in the wide layout.
    private var readable = NSLayoutConstraint()
    private var phoneLayout: [NSLayoutConstraint] = []
    private var wideLayout: [NSLayoutConstraint] = []
    private var wide: Bool?

    override func layoutSubviews() {
        setWide(Self.isWide(bounds.size))
        note.preferredMaxLayoutWidth = listWidth
        super.layoutSubviews()
    }

    /// The width of the checklist: the full column, or one half of it in the wide layout.
    private var listWidth: CGFloat {
        let column = min(readable.constant, safeAreaLayoutGuide.layoutFrame.width - 48)
        return wide == true ? (column - body.spacing) / 2 : column
    }

    private func setWide(_ wide: Bool) {
        guard wide != self.wide else { return }
        self.wide = wide
        NSLayoutConstraint.deactivate(wide ? phoneLayout : wideLayout)
        NSLayoutConstraint.activate(wide ? wideLayout : phoneLayout)
        body.axis = wide ? .horizontal : .vertical
        body.spacing = wide ? 20 : 0
        middle.isHidden = wide
        above.isHidden = !wide
        below.isHidden = !wide
        actionsSpace.isHidden = !wide
        readable.constant = wide ? 680 : 560
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("the files view is made in code")
    }

    /// Shows the files that the player gave until now, and an error, if any.
    func show(_ state: FilesState) {
        let given = state.given
        drop.complete = given.ready
        data.show(.needed(given.data, in: given))
        program.show(.needed(given.program, in: given))
        sounds.show(given.sounds > 0 ? .count(Int(given.sounds)) : .optional)
        music.show(
            given.musicInSounds ? .inSounds : given.music > 0 ? .count(Int(given.music)) : .optional)
        help.show(given.help.map(CheckRow.State.file) ?? .optional)
        message.text = state.error
        message.isHidden = state.error == nil
        notes.arrangedSubviews.forEach { $0.removeFromSuperview() }
        state.notes.map(note).forEach(notes.addArrangedSubview)
        notes.isHidden = state.notes.isEmpty
        play.isEnabled = given.ready
    }

    private func note(_ note: (game: UiGame, lines: [String])) -> UIView {
        let lines = note.lines.enumerated().map { index, line in
            gameLabel(line, Fonts.text(16), index == 0 && note.lines.count > 1 ? Palette.text : Palette.secondary)
        }
        let column = UIStackView(arrangedSubviews: lines)
        column.axis = .vertical
        let row = UIStackView(
            arrangedSubviews: [GameIcon(game: note.game, size: lines.count > 1 ? 28 : 20, color: Palette.secondary), column])
        row.spacing = 10
        row.alignment = .center
        return row
    }

    // MARK: Drop

    func dropInteraction(_ interaction: UIDropInteraction, canHandle session: UIDropSession) -> Bool {
        session.hasItemsConforming(toTypeIdentifiers: [UTType.item.identifier])
    }

    func dropInteraction(_ interaction: UIDropInteraction,
                         sessionDidUpdate session: UIDropSession) -> UIDropProposal {
        drop.dropping = true
        return UIDropProposal(operation: .copy)
    }

    func dropInteraction(_ interaction: UIDropInteraction, sessionDidExit session: UIDropSession) {
        drop.dropping = false
    }

    func dropInteraction(_ interaction: UIDropInteraction, sessionDidEnd session: UIDropSession) {
        drop.dropping = false
    }

    /// Each dropped item comes as its file in place (a folder too), or else as a copy in a
    /// temporary folder. The URL is valid only in the callback, so the app copies the game
    /// files to a folder of its own, and gives this folder to `onFiles`, after all items.
    func dropInteraction(_ interaction: UIDropInteraction, performDrop session: UIDropSession) {
        let group = DispatchGroup()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Dropped")
        try? FileManager.default.removeItem(at: folder)
        for (index, item) in session.items.enumerated() {
            let provider = item.itemProvider
            let isFolder = provider.hasItemConformingToTypeIdentifier(UTType.folder.identifier)
            guard let type = isFolder
                ? UTType.folder.identifier : provider.registeredTypeIdentifiers.first
            else { continue }
            group.enter()
            provider.loadInPlaceFileRepresentation(forTypeIdentifier: type) { url, _, _ in
                defer { group.leave() }
                guard let url else { return }
                GameFiles.keepForNow(url, in: folder.appendingPathComponent(String(index)))
            }
        }
        group.notify(queue: .main) { [weak self] in self?.onFiles([folder], nil) }
    }
}

/// One of two complete games to choose from: its icon, its name, its files and a button.
private final class GameCard: UIView {
    init(given: UiGameFiles, onUse: @escaping () -> Void) {
        super.init(frame: .zero)
        let game = given.game
        layer.cornerRadius = 16
        layer.borderWidth = 1
        layer.borderColor = Palette.line.cgColor
        backgroundColor = Palette.well
        let use = GameButton(title: Texts.text("apple-files-use"), primary: true, game: game)
        use.accessibilityLabel = [Texts.text("apple-files-use"), game?.name ?? ""].joined(separator: ": ")
        use.addAction(UIAction { _ in onUse() }, for: .primaryActionTriggered)
        let name = gameLabel(game?.name ?? "", Fonts.heading(20), Palette.accent(of: game), .center)
        let contents = gameLabel(given.contents, Fonts.text(16), Palette.secondary, .center)
        contents.setContentHuggingPriority(.required, for: .vertical)
        let space = UIView()
        let spaceHeight = space.heightAnchor.constraint(equalToConstant: 12)
        spaceHeight.priority = .init(700)
        let column = UIStackView(arrangedSubviews: [
            GameIcon(game: game, size: 64, color: nil), name, contents, space, use,
        ])
        column.axis = .vertical
        column.alignment = .center
        column.spacing = 12
        column.setCustomSpacing(0, after: contents)
        column.translatesAutoresizingMaskIntoConstraints = false
        addSubview(column)
        NSLayoutConstraint.activate([
            spaceHeight,
            use.widthAnchor.constraint(equalToConstant: use.intrinsicContentSize.width + 44),
            column.topAnchor.constraint(equalTo: topAnchor, constant: 18),
            column.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -18),
            column.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 18),
            column.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -18),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }
}

/// The drop place: a dashed frame with a folder and the words. A tap opens the file box.
private final class DropPlace: UIControl {
    private let border = CAShapeLayer()
    private let icon = GameIcon(game: Palette.game, size: 40, color: Palette.gold)
    /// The game has its needed files: its icon has its colors.
    var complete = false { didSet { icon.paint(complete ? nil : Palette.gold) } }
    /// Files are dragged over the screen.
    var dropping = false { didSet { update() } }

    init(kind: FilesState.Kind) {
        super.init(frame: .zero)
        layer.cornerRadius = 16
        border.fillColor = nil
        border.lineWidth = 2
        border.lineDashPattern = [8, 6]
        layer.addSublayer(border)
        let choose = Texts.text(
            kind == .mixed ? "apple-files-mixed-choose" : "apple-files-choose-folder")
        let title = gameLabel(
            Palette.game?.name ?? choose,
            Fonts.heading(18), Palette.text, .center)
        let hint = gameLabel(Texts.text("apple-files-drop-from-files"), Fonts.text(16), Palette.secondary, .center)
        let column = UIStackView(arrangedSubviews: [icon, title, hint])
        column.axis = .vertical
        column.alignment = .center
        column.spacing = 8
        column.isUserInteractionEnabled = false
        column.translatesAutoresizingMaskIntoConstraints = false
        addSubview(column)
        NSLayoutConstraint.activate([
            column.centerXAnchor.constraint(equalTo: centerXAnchor),
            column.centerYAnchor.constraint(equalTo: centerYAnchor),
            column.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor, constant: 12),
        ])
        isAccessibilityElement = true
        accessibilityTraits = .button
        accessibilityLabel = choose
        update()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }

    override var isHighlighted: Bool {
        didSet { update() }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        border.frame = bounds
        border.path = UIBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: 1), cornerRadius: 16).cgPath
    }

    private func update() {
        let lit = dropping || isHighlighted
        border.strokeColor = (lit ? Palette.gold : Palette.dashed).cgColor
        backgroundColor = lit ? Palette.dropTarget : Palette.well
    }
}

