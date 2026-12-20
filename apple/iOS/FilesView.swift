import UIKit
import UniformTypeIdentifiers

/// The full screen that asks for the files of the original game (design B of the files
/// screen): a drop place that also opens the file box, a checklist of the files that the
/// player gave, and Play, which starts the game when both needed files are there. The
/// whole screen takes dropped files and folders (for example from the Files app in Split
/// View); the app keeps only the game files.
final class FilesView: UIView, UIDropInteractionDelegate {
    /// The player dropped files or folders: the app kept the game files in them, and
    /// gives the count of the kept files.
    var onDropped: (GameFiles.Stored) -> Void = { _ in }
    /// The player tapped the drop place.
    var onChoose: () -> Void = {}
    /// The player tapped Play.
    var onPlay: () -> Void = {}
    /// The player tapped Cancel.
    var onCancel: () -> Void = {}
    /// Where the dropped files go.
    private let folder: URL

    private let drop = DropPlace()
    private let data = CheckRow(name: Texts.text("apple-files-data"))
    private let program = CheckRow(name: Texts.text("apple-files-program"))
    private let sounds = CheckRow(name: Texts.text("apple-files-sounds"))
    private let music = CheckRow(name: Texts.text("apple-files-music"))
    private let help = CheckRow(name: Texts.text("apple-files-help"))
    private let message = UILabel()
    private let play = GameButton(title: Texts.text("apple-files-play"), primary: true)

    /// `changes`: a game runs with other files, and the player gives a new set (with Cancel).
    init(changes: Bool, folder: URL) {
        self.folder = folder
        super.init(frame: .zero)
        backgroundColor = Palette.background
        addInteraction(UIDropInteraction(delegate: self))

        let title = UILabel()
        title.attributedText = NSAttributedString(
            string: Texts.text(changes ? "apple-files-change-title" : "apple-files-title").uppercased(),
            attributes: [.font: Fonts.title(26), .foregroundColor: Palette.title, .kern: 26 * 0.1])
        title.numberOfLines = 0
        let text = label(
            Texts.text(changes ? "apple-files-change-intro" : "apple-files-intro-device"),
            Fonts.text(17), Palette.secondary)
        drop.addAction(UIAction { [weak self] _ in self?.onChoose() }, for: .primaryActionTriggered)
        let note = label(Texts.text("apple-files-optional-note"), Fonts.text(15), Palette.secondary)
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
        body.addArrangedSubview(drop)
        body.addArrangedSubview(middle)
        body.addArrangedSubview(list)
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
        actions.addArrangedSubview(play)
        let column = UIStackView(arrangedSubviews: [
            above, header, spaces[0], body, spaces[1], message, actions, below,
        ])
        column.axis = .vertical
        column.setCustomSpacing(12, after: message)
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
        phoneLayout = [
            drop.heightAnchor.constraint(equalToConstant: 190),
            spaces[1].heightAnchor.constraint(equalTo: spaces[0].heightAnchor),
            middle.heightAnchor.constraint(equalTo: spaces[0].heightAnchor),
        ]
        wideLayout = [
            drop.heightAnchor.constraint(equalTo: list.heightAnchor),
            drop.widthAnchor.constraint(equalTo: list.widthAnchor),
            spaces[0].heightAnchor.constraint(equalToConstant: 24),
            spaces[1].heightAnchor.constraint(equalToConstant: 24),
            play.widthAnchor.constraint(equalToConstant: 200),
        ]
        setWide(false)
    }

    // MARK: Layout

    /// The phone layout: one column, the header at the top, Play at the bottom, and equal
    /// spaces between them. The wide layout (iPad, a large window): the desktop layout of
    /// design B in the middle of the screen, the drop place beside the checklist, and Play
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
        super.layoutSubviews()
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
    func show(_ given: GameFiles.Given, error: String? = nil) {
        data.show(given.data.map(CheckRow.State.file) ?? .needed)
        program.show(given.program.map(CheckRow.State.file) ?? .needed)
        sounds.show(given.sounds > 0 ? .count(given.sounds) : .optional)
        music.show(given.music > 0 ? .count(given.music) : .optional)
        help.show(given.help.map(CheckRow.State.file) ?? .optional)
        message.text = error
        message.isHidden = error == nil
        play.isEnabled = given.ready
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
    /// temporary folder. The URL is valid only in the callback, so the app keeps the game
    /// files there, and tells `onDropped` one time, after all items.
    func dropInteraction(_ interaction: UIDropInteraction, performDrop session: UIDropSession) {
        let group = DispatchGroup()
        let lock = NSLock()
        var stored = GameFiles.Stored()
        for item in session.items {
            let provider = item.itemProvider
            let isFolder = provider.hasItemConformingToTypeIdentifier(UTType.folder.identifier)
            guard let type = isFolder
                ? UTType.folder.identifier : provider.registeredTypeIdentifiers.first
            else { continue }
            group.enter()
            provider.loadInPlaceFileRepresentation(forTypeIdentifier: type) { [folder] url, _, _ in
                defer { group.leave() }
                guard let url else { return }
                lock.lock()
                stored += GameFiles.store([url], in: folder)
                lock.unlock()
            }
        }
        group.notify(queue: .main) { [weak self] in self?.onDropped(stored) }
    }
}

/// A text that wraps, with the line box of the Rust UI (1.3 em, `LINE_HEIGHT_EM`).
private func label(_ text: String, _ font: UIFont, _ color: UIColor,
                   _ alignment: NSTextAlignment = .natural) -> UILabel {
    let lines = NSMutableParagraphStyle()
    lines.lineSpacing = font.pointSize * 0.3
    lines.alignment = alignment
    let label = UILabel()
    label.attributedText = NSAttributedString(
        string: text, attributes: [.font: font, .foregroundColor: color, .paragraphStyle: lines])
    label.numberOfLines = 0
    return label
}

/// The drop place: a dashed frame with a folder and the words. A tap opens the file box.
private final class DropPlace: UIControl {
    private let border = CAShapeLayer()
    /// Files are dragged over the screen.
    var dropping = false { didSet { update() } }

    init() {
        super.init(frame: .zero)
        layer.cornerRadius = 16
        border.fillColor = nil
        border.lineWidth = 2
        border.lineDashPattern = [8, 6]
        layer.addSublayer(border)
        let icon = UIImageView(image: UIImage(
            systemName: "folder.badge.plus",
            withConfiguration: UIImage.SymbolConfiguration(pointSize: 40, weight: .light)))
        icon.tintColor = Palette.gold
        icon.contentMode = .center
        let title = label(Texts.text("apple-files-choose-folder"), Fonts.heading(18), Palette.text, .center)
        let hint = label(Texts.text("apple-files-drop-from-files"), Fonts.text(16), Palette.secondary, .center)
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
        accessibilityLabel = Texts.text("apple-files-choose-folder")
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

/// One row of the checklist: a mark, the name, and the state at the right (a file name,
/// a count, NEEDED or Optional).
private final class CheckRow: UIView {
    enum State {
        case file(String)
        case count(Int)
        case needed
        case optional
    }

    private let mark = UIImageView()
    private let nameLabel = UILabel()
    private let value = UILabel()
    private let badge = UILabel()

    init(name: String) {
        super.init(frame: .zero)
        nameLabel.text = name
        nameLabel.textColor = Palette.text
        mark.preferredSymbolConfiguration = .init(pointSize: 18, weight: .medium)
        badge.attributedText = NSAttributedString(
            string: Texts.text("apple-files-needed").uppercased(),
            attributes: [.font: Fonts.heading(12), .foregroundColor: Palette.background, .kern: 12 * 0.08])
        badge.backgroundColor = Palette.title
        badge.textAlignment = .center
        badge.layer.cornerRadius = 4
        badge.clipsToBounds = true
        let space = UIView()
        space.setContentHuggingPriority(.init(1), for: .horizontal)
        let row = UIStackView(arrangedSubviews: [mark, nameLabel, space, value, badge])
        row.spacing = 12
        row.alignment = .center
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.topAnchor.constraint(equalTo: topAnchor, constant: 12),
            row.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -12),
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
            row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            badge.widthAnchor.constraint(equalToConstant: badge.intrinsicContentSize.width + 14),
            badge.heightAnchor.constraint(equalToConstant: 24),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }

    func show(_ state: State) {
        var done = false
        var needed = false
        switch state {
        case .file(let name):
            done = true
            value.text = name
            value.font = Fonts.mono(14)
            value.textColor = Palette.doneText
        case .count(let count):
            done = true
            value.text = Texts.text("apple-files-found", String(count))
            value.font = Fonts.text(16)
            value.textColor = Palette.secondary
        case .needed:
            needed = true
        case .optional:
            value.text = Texts.text("apple-files-optional")
            value.font = Fonts.text(16)
            value.textColor = Palette.secondary
        }
        badge.isHidden = !needed
        value.isHidden = needed
        nameLabel.font = Fonts.text(17, weight: needed ? 600 : 400)
        mark.image = UIImage(systemName: done ? "checkmark.circle" : "circle.dashed")
        mark.tintColor = done ? Palette.done : needed ? Palette.title : Palette.dashed
        isAccessibilityElement = true
        accessibilityLabel = [nameLabel.text, needed ? Texts.text("apple-files-needed").lowercased() : value.text].compactMap { $0 }.joined(separator: ", ")
    }
}

private final class Divider: UIView {
    init() {
        super.init(frame: .zero)
        backgroundColor = Palette.line
        heightAnchor.constraint(equalToConstant: 1).isActive = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }
}

/// A button as the Rust UI draws one (`ButtonKind` in `da-ui-model/src/screens/sheet.rs`):
/// 48 points high, corner 12, Josefin Sans in capitals with a tracking of 0.06 em. The main
/// button is gold with dark text, the other one has only a border; at 45 % opacity while
/// disabled.
private final class GameButton: UIButton {
    init(title: String, primary: Bool) {
        super.init(frame: .zero)
        setAttributedTitle(NSAttributedString(
            string: title.uppercased(),
            attributes: [
                .font: Fonts.heading(16), .kern: 16 * 0.06,
                .foregroundColor: primary ? Palette.background : Palette.text,
            ]),
            for: .normal)
        if primary {
            backgroundColor = Palette.gold
        } else {
            layer.borderWidth = 1
            layer.borderColor = Palette.lineStrong.cgColor
        }
        layer.cornerRadius = 12
        heightAnchor.constraint(equalToConstant: 48).isActive = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }

    override var isEnabled: Bool {
        didSet { alpha = isEnabled ? 1 : 0.45 }
    }

    /// The title with its capitals in the middle of the button (`GameFonts.capitalsShift`).
    override func layoutSubviews() {
        super.layoutSubviews()
        titleLabel?.frame.origin.y += GameFonts.capitalsShift(Fonts.heading(16))
    }
}

/// The fonts of the Rust UI (`FontRole` in `da-ui-model/src/theme.rs`).
private enum Fonts {
    static func title(_ size: CGFloat) -> UIFont { GameFonts.font(.josefinSans, size: size, weight: 700) }
    static func heading(_ size: CGFloat) -> UIFont { GameFonts.font(.josefinSans, size: size, weight: 700) }
    /// The `Ui` role: the interface text of the dialogs.
    static func text(_ size: CGFloat, weight: CGFloat = 400) -> UIFont {
        GameFonts.font(.josefinSans, size: size, weight: weight)
    }
    static func mono(_ size: CGFloat) -> UIFont { GameFonts.font(.jetBrainsMono, size: size) }
}

/// The colours of the Rust UI (`da-ui-model/src/theme.rs`).
private enum Palette {
    static let background = rgb(0x17, 0x13, 0x0F)
    static let well = rgb(0x1A, 0x15, 0x11)
    static let line = rgb(0x3A, 0x2F, 0x22)
    static let lineStrong = rgb(0x4A, 0x3B, 0x2A)
    static let dashed = rgb(0x6B, 0x5A, 0x3E)
    static let title = rgb(0xF0, 0xC4, 0x6A)
    static let gold = rgb(0xD9, 0xA4, 0x41)
    static let text = rgb(0xF2, 0xE8, 0xD5)
    static let secondary = rgb(0xBF, 0xAE, 0x90)
    static let done = rgb(0x7F, 0xAE, 0x6A)
    static let doneText = rgb(0xB9, 0xE0, 0xA5)
    static let error = rgb(0xE8, 0x82, 0x6A)
    static let dropTarget = UIColor(red: 0xD9 / 255, green: 0xA4 / 255, blue: 0x41 / 255, alpha: 0.1)

    private static func rgb(_ r: Int, _ g: Int, _ b: Int) -> UIColor {
        UIColor(red: CGFloat(r) / 255, green: CGFloat(g) / 255, blue: CGFloat(b) / 255, alpha: 1)
    }
}
