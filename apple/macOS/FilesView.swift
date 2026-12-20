import AppKit

/// The screen that asks for the files of the original game, in a small window before the
/// game window (design B of the files screen): a drop place for the game folder or single
/// files, with a button for the file box, and a checklist of the files that the player
/// gave. The whole view takes dropped files and folders (the app keeps only the game
/// files); the app icon in the Dock takes them too (`AppDelegate`). Play starts the game
/// when both needed files are there.
final class FilesView: NSView {
    /// The player dropped these files or folders.
    var onFiles: ([URL]) -> Void = { _ in }
    /// The player pressed Choose.
    var onChoose: () -> Void = {}
    /// The player pressed Play.
    var onPlay: () -> Void = {}
    /// The player pressed Cancel.
    var onCancel: () -> Void = {}

    private let drop = DropPlace()
    private let data = CheckRow(name: Texts.text("apple-files-data"))
    private let program = CheckRow(name: Texts.text("apple-files-program"))
    private let sounds = CheckRow(name: Texts.text("apple-files-sounds"))
    private let music = CheckRow(name: Texts.text("apple-files-music"))
    private let help = CheckRow(name: Texts.text("apple-files-help"))
    private let message = NSTextField(wrappingLabelWithString: "")
    private let play = GameButton(title: Texts.text("apple-files-play"), primary: true)

    /// The view has the height of its content: give the window `fittingSize`. `changes`: a game
    /// runs with other files, and the player gives a new set (with Cancel in place of Quit).
    init(changes: Bool) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = Palette.background.cgColor
        registerForDraggedTypes([.fileURL])

        let title = NSTextField(labelWithString: "")
        title.attributedStringValue = NSAttributedString(
            string: Texts.text(changes ? "apple-files-change-title" : "apple-files-title").uppercased(),
            attributes: [.font: Fonts.title(22), .foregroundColor: Palette.title, .kern: 22 * 0.1])
        let text = label(
            Texts.text(changes ? "apple-files-change-intro" : "apple-files-intro-computer"),
            Fonts.text(16), Palette.secondary)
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
        let body = NSStackView(views: [drop, list])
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
        let space = NSView()
        space.setContentHuggingPriority(.init(1), for: .horizontal)
        let buttons = NSStackView(views: [message, space, quit, play])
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
            drop.heightAnchor.constraint(equalTo: list.heightAnchor),
        ])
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
        message.stringValue = error ?? ""
        play.isEnabled = given.ready
        // Return presses the next step: Choose, then Play.
        play.keyEquivalent = given.ready ? "\r" : ""
        drop.choose.keyEquivalent = given.ready ? "" : "\r"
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
    field.attributedStringValue = NSAttributedString(
        string: text, attributes: [.font: font, .foregroundColor: color, .paragraphStyle: lines])
    return field
}

/// The drop place: a dashed frame with a folder, the words, and the Choose button.
private final class DropPlace: NSView {
    private let border = CAShapeLayer()
    let choose = GameButton(title: Texts.text("apple-files-choose"), primary: true)
    var highlighted = false { didSet { update() } }

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 14
        border.fillColor = nil
        border.lineWidth = 2
        border.lineDashPattern = [8, 6]
        layer?.addSublayer(border)
        let icon = NSImageView()
        icon.image = NSImage(systemSymbolName: "folder.badge.plus", accessibilityDescription: nil)
        icon.symbolConfiguration = .init(pointSize: 40, weight: .light)
        icon.contentTintColor = Palette.gold
        let title = label(Texts.text("apple-files-drop-folder"), Fonts.heading(17), Palette.text, .center)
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
    }

    private let mark = NSImageView()
    private let nameLabel = NSTextField(labelWithString: "")
    private let value = NSTextField(labelWithString: "")
    private let badge = Badge(text: Texts.text("apple-files-needed").uppercased())

    init(name: String) {
        super.init(frame: .zero)
        nameLabel.stringValue = name
        nameLabel.textColor = Palette.text
        mark.symbolConfiguration = .init(pointSize: 16, weight: .medium)
        let row = NSStackView(views: [mark, nameLabel, NSView(), value, badge])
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
        switch state {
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
        case .needed:
            needed = true
        case .optional:
            value.stringValue = Texts.text("apple-files-optional")
            value.font = Fonts.text(15)
            value.textColor = Palette.secondary
        }
        badge.isHidden = !needed
        value.isHidden = needed
        nameLabel.font = Fonts.text(16, weight: needed ? 600 : 400)
        mark.image = NSImage(
            systemSymbolName: done ? "checkmark.circle" : "circle.dashed",
            accessibilityDescription: done ? Texts.text("apple-files-added") : needed ? Texts.text("apple-files-needed") : Texts.text("apple-files-not-added"))
        mark.contentTintColor = done ? Palette.done : needed ? Palette.title : Palette.dashed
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
/// drawn at 45 % opacity.
private final class GameButton: NSButton {
    init(title: String, primary: Bool) {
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
            layer?.backgroundColor = Palette.gold.cgColor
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
    static let dropTarget = NSColor(srgbRed: 0xD9 / 255, green: 0xA4 / 255, blue: 0x41 / 255, alpha: 0.1)

    private static func rgb(_ r: Int, _ g: Int, _ b: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(r) / 255, green: CGFloat(g) / 255, blue: CGFloat(b) / 255, alpha: 1)
    }
}
