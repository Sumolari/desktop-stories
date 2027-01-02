import AppKit

/// The screen that asks for the files of the original game, in a small window before the
/// game window (design A2 of the files screen): a drop place for the game folder or single
/// files, with a button for the file box, and a checklist of the files that the player
/// gave. The whole view takes dropped files and folders (the app keeps only the game
/// files); the app icon in the Dock takes them too (`AppDelegate`). Play starts the game
/// when both needed files are there.
final class FilesView: NSView {
    /// The player dropped these files or folders.
    var onFiles: ([URL]) -> Void = { _ in }
    /// The player chose one of the two games in these files.
    var onUse: ([URL], UiGame) -> Void = { _, _ in }
    /// The player pressed Choose.
    var onChoose: () -> Void = {}
    /// The player pressed Play.
    var onPlay: () -> Void = {}
    /// The player pressed Cancel.
    var onCancel: () -> Void = {}

    let kind: FilesState.Kind
    private var cards: [GameCard] = []
    private let notes = NSStackView()
    private let drop: DropPlace
    private let data = CheckRow(name: Texts.text("apple-files-data"))
    private let program = CheckRow(name: Texts.text("apple-files-program"))
    private let sounds = CheckRow(name: Texts.text("apple-files-sounds"))
    private let music = CheckRow(name: Texts.text("apple-files-music"))
    private let help = CheckRow(name: Texts.text("apple-files-help"))
    private let message = NSTextField(wrappingLabelWithString: "")
    private let play = GameButton(title: Texts.text("apple-files-play"), primary: true)

    /// The view has the height of its content: give the window `fittingSize`. `changes`: a game
    /// runs with other files, and the player gives a new set (with Cancel in place of Quit).
    init(changes: Bool, state: FilesState) {
        kind = state.kind
        drop = DropPlace(kind: state.kind)
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = Palette.background.cgColor
        registerForDraggedTypes([.fileURL])

        let words = state.header(
            changes: changes, intro: Texts.text("apple-files-intro-computer"))
        let title = NSTextField(labelWithString: "")
        title.attributedStringValue = NSAttributedString(
            string: words.title.uppercased(),
            attributes: [.font: Fonts.title(22),
                         .foregroundColor: kind == .mixed ? Palette.error : Palette.title, .kern: 22 * 0.1])
        let text = label(words.text, Fonts.text(16), Palette.secondary)
        let header = NSStackView(views: [title, text])
        header.orientation = .vertical
        header.alignment = .leading
        header.spacing = 6

        drop.choose.target = self
        drop.choose.action = #selector(choose(_:))
        let note = label(Texts.text("apple-files-optional-note"), Fonts.text(14), Palette.secondary)
        let rows: [NSView] = [
            data, Divider(), program, Divider(), sounds, Divider(), music, Divider(), help, note,
        ]
        let list = NSStackView(views: rows)
        list.orientation = .vertical
        list.alignment = .leading
        list.spacing = 0
        list.setCustomSpacing(10, after: help)
        for row in rows {
            row.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
        }
        cards = state.stored.choice.map { given in
            GameCard(given: given) { [weak self] in
                if let game = given.game { self?.onUse(state.stored.waiting, game) }
            }
        }
        let body = NSStackView(views: kind == .choice ? cards : [drop, list])
        body.distribution = .fillEqually
        body.alignment = .top
        body.spacing = 20

        message.font = Fonts.text(14)
        message.textColor = Palette.error
        message.setContentHuggingPriority(.defaultLow, for: .horizontal)
        message.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let quit = GameButton(
            title: Texts.text(changes ? "apple-files-cancel" : "apple-files-quit"), primary: false)
        if changes {
            quit.target = self
            quit.action = #selector(cancel(_:))
            quit.keyEquivalent = "\u{1b}"
        } else {
            quit.target = NSApplication.shared
            quit.action = #selector(NSApplication.terminate(_:))
        }
        play.target = self
        play.action = #selector(play(_:))
        let change = GameButton(title: Texts.text("apple-files-change-folder"), primary: false)
        change.target = self
        change.action = #selector(choose(_:))
        notes.spacing = 18
        let space = NSView()
        space.setContentHuggingPriority(.init(1), for: .horizontal)
        let buttons = NSStackView(
            views: [notes, message, space, quit, kind == .choice ? change : play])
        buttons.spacing = 10

        let column = NSStackView(views: [header, body, buttons])
        column.orientation = .vertical
        column.alignment = .leading
        column.spacing = 18
        column.translatesAutoresizingMaskIntoConstraints = false
        addSubview(column)
        NSLayoutConstraint.activate([
            widthAnchor.constraint(equalToConstant: 640),
            column.topAnchor.constraint(equalTo: topAnchor, constant: 24),
            column.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 28),
            column.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -28),
            column.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -24),
            header.widthAnchor.constraint(equalTo: column.widthAnchor),
            body.widthAnchor.constraint(equalTo: column.widthAnchor),
            buttons.widthAnchor.constraint(equalTo: column.widthAnchor),
        ])
        if kind == .choice {
            cards[0].heightAnchor.constraint(equalTo: cards[1].heightAnchor).isActive = true
        } else {
            drop.heightAnchor.constraint(equalTo: list.heightAnchor).isActive = true
        }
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
        message.stringValue = state.error ?? ""
        message.isHidden = state.error == nil
        notes.setViews(state.notes.map(note), in: .leading)
        if kind == .choice {
            cards.first?.use.keyEquivalent = "\r"
            return
        }
        play.isEnabled = given.ready
        // Return presses the next step: Choose, then Play.
        play.keyEquivalent = given.ready ? "\r" : ""
        drop.choose.keyEquivalent = given.ready ? "" : "\r"
    }

    private func note(_ note: (game: UiGame, lines: [String])) -> NSView {
        let lines = note.lines.enumerated().map { index, line in
            label(line, Fonts.text(15), index == 0 && note.lines.count > 1 ? Palette.text : Palette.secondary)
        }
        let column = NSStackView(views: lines)
        column.orientation = .vertical
        column.alignment = .leading
        column.spacing = 0
        let row = NSStackView(
            views: [GameIcon(game: note.game, size: lines.count > 1 ? 28 : 20, color: Palette.secondary), column])
        row.spacing = 8
        return row
    }

    @objc private func choose(_ sender: Any?) { onChoose() }
    @objc private func play(_ sender: Any?) { onPlay() }
    @objc private func cancel(_ sender: Any?) { onCancel() }

    // MARK: Drop

    /// The dropped files that the app can take: game files and folders.
    private static func urls(_ info: NSDraggingInfo) -> [URL] {
        let urls = info.draggingPasteboard.readObjects(
            forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        return urls.filter {
            GameFiles.isGameFile($0)
                || (try? $0.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true
        }
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        let take = !Self.urls(sender).isEmpty
        drop.highlighted = take
        return take ? .copy : []
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        drop.highlighted = false
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        drop.highlighted = false
        let urls = Self.urls(sender)
        guard !urls.isEmpty else { return false }
        onFiles(urls)
        return true
    }
}

/// A text that wraps, with the line box of the Rust UI (1.3 em, `LINE_HEIGHT_EM`).
private func label(_ text: String, _ font: NSFont, _ color: NSColor,
                   _ alignment: NSTextAlignment = .natural) -> NSTextField {
    let lines = NSMutableParagraphStyle()
    lines.lineSpacing = font.pointSize * 0.3
    lines.alignment = alignment
    let field = NSTextField(wrappingLabelWithString: "")
    // A click on a selectable field draws its text again in the system font.
    field.isSelectable = false
    field.attributedStringValue = NSAttributedString(
        string: text, attributes: [.font: font, .foregroundColor: color, .paragraphStyle: lines])
    return field
}

/// The icon of a game, or of the two games side by side.
private final class GameIcon: NSView {
    private let game: UiGame?
    private let size: CGFloat
    private var picture = CALayer()

    /// `color`: nil for the colors of the icon, when the game has its needed files.
    init(game: UiGame?, size: CGFloat, color: NSColor?) {
        self.game = game
        self.size = size
        super.init(frame: .zero)
        wantsLayer = true
        paint(color)
        NSLayoutConstraint.activate([
            widthAnchor.constraint(equalToConstant: GamePictures.width(for: game, size: size)),
            heightAnchor.constraint(equalToConstant: size),
        ])
    }

    func paint(_ color: NSColor?) {
        picture.removeFromSuperlayer()
        picture = GamePictures.icons(for: game, size: size, color: color?.cgColor)
        layer?.addSublayer(picture)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }
}

/// One of two complete games to choose from: its icon, its name, its files and a button.
private final class GameCard: NSView {
    let use: GameButton
    private let onUse: () -> Void

    init(given: UiGameFiles, onUse: @escaping () -> Void) {
        self.onUse = onUse
        let game = given.game
        use = GameButton(title: Texts.text("apple-files-use"), primary: true, game: game)
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 16
        layer?.borderWidth = 1
        layer?.borderColor = Palette.line.cgColor
        layer?.backgroundColor = Palette.well.cgColor
        use.target = self
        use.action = #selector(pressed(_:))
        use.setAccessibilityLabel([Texts.text("apple-files-use"), game?.name ?? ""].joined(separator: ": "))
        let name = label(game?.name ?? "", Fonts.heading(20), Palette.accent(of: game), .center)
        let contents = label(given.contents, Fonts.text(15), Palette.secondary, .center)
        let space = NSView()
        space.setContentHuggingPriority(.init(1), for: .vertical)
        let column = NSStackView(
            views: [GameIcon(game: game, size: 64, color: nil), name, contents, space, use])
        column.orientation = .vertical
        column.spacing = 12
        column.setCustomSpacing(0, after: contents)
        column.translatesAutoresizingMaskIntoConstraints = false
        addSubview(column)
        NSLayoutConstraint.activate([
            space.heightAnchor.constraint(greaterThanOrEqualToConstant: 12),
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

    @objc private func pressed(_ sender: Any?) { onUse() }
}

/// The drop place: a dashed frame with a folder, the words, and the Choose button.
private final class DropPlace: NSView {
    private let border = CAShapeLayer()
    private let icon = GameIcon(game: Palette.game, size: 40, color: Palette.gold)
    /// The game has its needed files: its icon has its colors.
    var complete = false { didSet { icon.paint(complete ? nil : Palette.gold) } }
    let choose = GameButton(title: Texts.text("apple-files-choose"), primary: true)
    var highlighted = false { didSet { update() } }

    init(kind: FilesState.Kind) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 14
        border.fillColor = nil
        border.lineWidth = 2
        border.lineDashPattern = [8, 6]
        layer?.addSublayer(border)
        let title = label(
            Palette.game?.name ?? (kind == .mixed
                ? Texts.text("apple-files-mixed-drop") : Texts.text("apple-files-drop-folder")),
            Fonts.heading(17), Palette.text, .center)
        let hint = label(
            Texts.text("apple-files-drop-hint"), Fonts.text(15), Palette.secondary, .center)
        let column = NSStackView(views: [icon, title, hint, choose])
        column.orientation = .vertical
        column.spacing = 8
        column.setCustomSpacing(16, after: hint)
        column.translatesAutoresizingMaskIntoConstraints = false
        addSubview(column)
        NSLayoutConstraint.activate([
            column.centerXAnchor.constraint(equalTo: centerXAnchor),
            column.centerYAnchor.constraint(equalTo: centerYAnchor),
            column.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor, constant: 12),
            column.topAnchor.constraint(greaterThanOrEqualTo: topAnchor, constant: 12),
        ])
        update()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }

    override func layout() {
        super.layout()
        border.frame = bounds
        border.path = CGPath(
            roundedRect: bounds.insetBy(dx: 1, dy: 1), cornerWidth: 14, cornerHeight: 14,
            transform: nil)
    }

    private func update() {
        border.strokeColor = (highlighted ? Palette.gold : Palette.dashed).cgColor
        layer?.backgroundColor = (highlighted ? Palette.dropTarget : Palette.well).cgColor
    }
}

/// One row of the checklist: a mark, the name, and the state at the right (a file name,
/// a count, NEEDED or Optional).
private final class CheckRow: NSView {
    enum State {
        case file(String)
        case count(Int)
        case needed
        case optional
        /// The music of Yoda Stories.
        case inSounds
        /// A file of this game, but the other needed file is from the other game.
        case mixed(String, UiGame)

        /// The state of a needed file.
        static func needed(_ name: String?, in given: UiGameFiles) -> State {
            guard let name else { return .needed }
            return given.mixedGame(of: name).map { .mixed(name, $0) } ?? .file(name)
        }
    }

    private let icon = NSStackView()
    private let mark = NSImageView()
    private let nameLabel = NSTextField(labelWithString: "")
    private let value = NSTextField(labelWithString: "")
    private let badge = Badge(text: Texts.text("apple-files-needed").uppercased())

    init(name: String) {
        super.init(frame: .zero)
        nameLabel.stringValue = name
        nameLabel.textColor = Palette.text
        mark.symbolConfiguration = .init(pointSize: 16, weight: .medium)
        let row = NSStackView(views: [mark, nameLabel, NSView(), icon, value, badge])
        row.spacing = 10
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.topAnchor.constraint(equalTo: topAnchor, constant: 9),
            row.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -9),
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
            row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }

    func show(_ state: State) {
        var done = false
        var needed = false
        var mixed: UiGame?
        switch state {
        case .mixed(let name, let game):
            mixed = game
            value.stringValue = name
            value.font = Fonts.mono(13)
            value.textColor = Palette.error
        case .file(let name):
            done = true
            value.stringValue = name
            value.font = Fonts.mono(13)
            value.textColor = Palette.doneText
        case .count(let count):
            done = true
            value.stringValue = Texts.text("apple-files-found", String(count))
            value.font = Fonts.text(15)
            value.textColor = Palette.secondary
        case .inSounds:
            done = true
            value.stringValue = Texts.text("apple-files-in-sounds")
            value.font = Fonts.text(15)
            value.textColor = Palette.secondary
        case .needed:
            needed = true
        case .optional:
            value.stringValue = Texts.text("apple-files-optional")
            value.font = Fonts.text(15)
            value.textColor = Palette.secondary
        }
        badge.isHidden = !needed
        value.isHidden = needed
        icon.isHidden = mixed == nil
        icon.setViews(mixed.map { [GameIcon(game: $0, size: 20, color: Palette.secondary)] } ?? [], in: .leading)
        nameLabel.font = Fonts.text(16, weight: needed || mixed != nil ? 600 : 400)
        mark.image = NSImage(
            systemSymbolName: mixed != nil ? "xmark.circle" : done ? "checkmark.circle" : "circle.dashed",
            accessibilityDescription: mixed != nil ? mixed?.name : done ? Texts.text("apple-files-added") : needed ? Texts.text("apple-files-needed") : Texts.text("apple-files-not-added"))
        mark.contentTintColor = mixed != nil ? Palette.error : done ? Palette.done : needed ? Palette.title : Palette.dashed
    }
}

/// The NEEDED badge: dark capitals on light gold.
private final class Badge: NSView {
    init(text: String) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = Palette.title.cgColor
        layer?.cornerRadius = 4
        let field = NSTextField(labelWithString: "")
        field.attributedStringValue = NSAttributedString(
            string: text,
            attributes: [.font: Fonts.heading(11), .foregroundColor: Palette.background, .kern: 11 * 0.08])
        field.translatesAutoresizingMaskIntoConstraints = false
        addSubview(field)
        NSLayoutConstraint.activate([
            field.topAnchor.constraint(equalTo: topAnchor, constant: 4),
            field.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -2),
            field.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 7),
            field.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -7),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }
}

private final class Divider: NSBox {
    init() {
        super.init(frame: .zero)
        boxType = .custom
        borderWidth = 0
        fillColor = Palette.line
        heightAnchor.constraint(equalToConstant: 1).isActive = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }
}

/// A button as the Rust UI draws one (`ButtonKind` in `da-ui-model/src/screens/sheet.rs`):
/// 48 points high, corner 12, Josefin Sans in capitals with a tracking of 0.06 em. The main
/// button is gold with dark text, the other one has only a border; a disabled button is
/// drawn at 45 % opacity. The colors are those of the skin.
private final class GameButton: NSButton {
    /// `game`: the colors of this game, else those of the screen.
    init(title: String, primary: Bool, game: UiGame? = nil) {
        super.init(frame: .zero)
        isBordered = false
        wantsLayer = true
        layer?.cornerRadius = 12
        setAccessibilityLabel(title)
        label = NSAttributedString(
            string: title.uppercased(),
            attributes: [
                .font: Fonts.button(16, weight: primary ? 700 : 600),
                .foregroundColor: primary ? Palette.background : Palette.text,
                .kern: 16 * 0.06,
            ])
        if primary {
            layer?.backgroundColor = Palette.accent(of: game ?? Palette.game).cgColor
        } else {
            layer?.borderWidth = 1
            layer?.borderColor = Palette.lineStrong.cgColor
        }
        self.title = ""
        NSLayoutConstraint.activate([
            heightAnchor.constraint(equalToConstant: 48),
            widthAnchor.constraint(equalToConstant: label.size().width + 44),
        ])
    }

    /// The title, drawn by `draw(_:)` with its capitals in the middle of the button.
    private var label = NSAttributedString()

    override func draw(_ dirtyRect: NSRect) {
        let size = label.size()
        let shift = (label.attribute(.font, at: 0, effectiveRange: nil) as? NSFont)
            .map { GameFonts.capitalsShift($0) } ?? 0
        let top = (bounds.height - size.height) / 2 + shift
        label.draw(at: NSPoint(
            x: (bounds.width - size.width) / 2,
            y: isFlipped ? top : bounds.height - top - size.height))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }

    override var isEnabled: Bool {
        didSet { alphaValue = isEnabled ? 1 : 0.45 }
    }

    // The focus ring follows the shape of the whole button, not only its title.
    override var focusRingMaskBounds: NSRect { bounds }

    override func drawFocusRingMask() {
        NSBezierPath(roundedRect: bounds, xRadius: 12, yRadius: 12).fill()
    }
}

/// The fonts of the Rust UI (`FontRole` in `da-ui-model/src/theme.rs`).
private enum Fonts {
    static func title(_ size: CGFloat) -> NSFont { GameFonts.font(.josefinSans, size: size, weight: 700) }
    static func heading(_ size: CGFloat) -> NSFont { GameFonts.font(.josefinSans, size: size, weight: 700) }
    static func button(_ size: CGFloat, weight: CGFloat) -> NSFont {
        GameFonts.font(.josefinSans, size: size, weight: weight)
    }
    /// The `Ui` role: the interface text of the dialogs.
    static func text(_ size: CGFloat, weight: CGFloat = 400) -> NSFont {
        GameFonts.font(.josefinSans, size: size, weight: weight)
    }
    static func mono(_ size: CGFloat) -> NSFont { GameFonts.font(.jetBrainsMono, size: size) }
}

/// The colours of the Rust UI (`da-ui-model/src/theme.rs`).
enum Palette {
    /// The game of the files that the player gave: its skin colors the screen.
    static var game: UiGame?

    /// The main color of a game.
    static func accent(of game: UiGame?) -> NSColor {
        NSColor(cgColor: GamePictures.color(0xD9A441, for: game)) ?? .clear
    }

    static var background: NSColor { color(0x17130F) }
    static var well: NSColor { color(0x1A1511) }
    static var line: NSColor { color(0x3A2F22) }
    static var lineStrong: NSColor { color(0x4A3B2A) }
    static var dashed: NSColor { color(0x6B5A3E) }
    static var title: NSColor { color(0xF0C46A) }
    static var gold: NSColor { color(0xD9A441) }
    static var text: NSColor { color(0xF2E8D5) }
    static var secondary: NSColor { color(0xBFAE90) }
    static var done: NSColor { color(0x7FAE6A) }
    static var doneText: NSColor { color(0xB9E0A5) }
    static var error: NSColor { color(0xE8826A) }
    static var dropTarget: NSColor { color(0xD9A441, alpha: 0.1) }

    private static func color(_ rgb: UInt32, alpha: CGFloat = 1) -> NSColor {
        NSColor(cgColor: GamePictures.color(rgb, for: game, alpha: alpha)) ?? .clear
    }
}
