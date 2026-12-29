import UIKit

/// The controls of the screens that UIKit draws before a game exists (the files screen of
/// iOS, the missing-files screen of tvOS), with the look of the Rust UI. On the TV all sizes
/// are larger, to read them from the sofa, as the TV text of the Rust UI.
enum Sizes {
    #if os(tvOS)
    static let scale: CGFloat = 1.75
    #else
    static let scale: CGFloat = 1
    #endif

    static func of(_ points: CGFloat) -> CGFloat { points * scale }
}

/// A text that wraps, with the line box of the Rust UI (1.3 em, `LINE_HEIGHT_EM`).
func gameLabel(_ text: String, _ font: UIFont, _ color: UIColor,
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

/// The title of a screen: capitals in gold, with a tracking of 0.1 em. The line is 1.3 em
/// high, with the room above the capitals, so the accents of capitals (Ñ, Á) show whole.
func gameTitle(_ text: String, color: UIColor = Palette.title) -> NSAttributedString {
    let font = Fonts.title(26)
    let lines = NSMutableParagraphStyle()
    lines.minimumLineHeight = font.pointSize * 1.3
    return NSAttributedString(
        string: text.uppercased(),
        attributes: [.font: font, .foregroundColor: color, .kern: font.pointSize * 0.1,
                     .paragraphStyle: lines])
}

/// The icon of a game, or of the two games side by side.
final class GameIcon: UIView {
    private let game: UiGame?
    private let size: CGFloat
    private var picture = CALayer()

    /// `color`: nil for the colors of the icon, when the game has its needed files.
    init(game: UiGame?, size: CGFloat, color: UIColor?) {
        self.game = game
        self.size = size
        super.init(frame: .zero)
        paint(color)
        NSLayoutConstraint.activate([
            widthAnchor.constraint(equalToConstant: GamePictures.width(for: game, size: size)),
            heightAnchor.constraint(equalToConstant: size),
        ])
    }

    func paint(_ color: UIColor?) {
        picture.removeFromSuperlayer()
        picture = GamePictures.icons(for: game, size: size, color: color?.cgColor)
        layer.addSublayer(picture)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("made in code")
    }
}

/// One row of the checklist: a mark, the name, and the state at the right (a file name,
/// a count, NEEDED or Optional).
final class CheckRow: UIView {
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

    private let icon = UIStackView()
    private let mark = UIImageView()
    private let nameLabel = UILabel()
    private let value = UILabel()
    private let badge = UILabel()

    init(name: String) {
        super.init(frame: .zero)
        nameLabel.text = name
        nameLabel.textColor = Palette.text
        mark.preferredSymbolConfiguration = .init(pointSize: Sizes.of(18), weight: .medium)
        badge.attributedText = NSAttributedString(
            string: Texts.text("apple-files-needed").uppercased(),
            attributes: [.font: Fonts.heading(12), .foregroundColor: Palette.background, .kern: Sizes.of(12) * 0.08])
        badge.backgroundColor = Palette.title
        badge.textAlignment = .center
        badge.layer.cornerRadius = Sizes.of(4)
        badge.clipsToBounds = true
        let space = UIView()
        space.setContentHuggingPriority(.init(1), for: .horizontal)
        let row = UIStackView(arrangedSubviews: [mark, nameLabel, space, icon, value, badge])
        row.spacing = Sizes.of(12)
        row.alignment = .center
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.topAnchor.constraint(equalTo: topAnchor, constant: Sizes.of(12)),
            row.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Sizes.of(12)),
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
            row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            badge.widthAnchor.constraint(equalToConstant: badge.intrinsicContentSize.width + Sizes.of(14)),
            badge.heightAnchor.constraint(equalToConstant: Sizes.of(24)),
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
            value.text = name
            value.font = Fonts.mono(14)
            value.textColor = Palette.error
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
        case .inSounds:
            done = true
            value.text = Texts.text("apple-files-in-sounds")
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
        icon.isHidden = mixed == nil
        icon.arrangedSubviews.forEach { $0.removeFromSuperview() }
        if let mixed { icon.addArrangedSubview(GameIcon(game: mixed, size: Sizes.of(20), color: Palette.secondary)) }
        nameLabel.font = Fonts.text(17, weight: needed || mixed != nil ? 600 : 400)
        mark.image = UIImage(
            systemName: mixed != nil ? "xmark.circle" : done ? "checkmark.circle" : "circle.dashed")
        mark.tintColor = mixed != nil ? Palette.error : done ? Palette.done : needed ? Palette.title : Palette.dashed
        isAccessibilityElement = true
        accessibilityLabel = [nameLabel.text, needed ? Texts.text("apple-files-needed").lowercased() : value.text, mixed?.name].compactMap { $0 }.joined(separator: ", ")
    }
}

final class Divider: UIView {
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
final class GameButton: UIButton {
    /// `game`: the colors of this game, else those of the screen.
    init(title: String, primary: Bool, game: UiGame? = nil) {
        super.init(frame: .zero)
        setAttributedTitle(NSAttributedString(
            string: title.uppercased(),
            attributes: [
                .font: Fonts.heading(16), .kern: Sizes.of(16) * 0.06,
                .foregroundColor: primary ? Palette.background : Palette.text,
            ]),
            for: .normal)
        if primary {
            backgroundColor = Palette.accent(of: game ?? Palette.game)
        } else {
            layer.borderWidth = 1
            layer.borderColor = Palette.lineStrong.cgColor
        }
        layer.cornerRadius = Sizes.of(12)
        heightAnchor.constraint(equalToConstant: Sizes.of(48)).isActive = true
    }

    #if os(tvOS)
    /// The focus look of the Rust UI on the TV: the button lifts, with a gold ring.
    override func didUpdateFocus(in context: UIFocusUpdateContext,
                                 with coordinator: UIFocusAnimationCoordinator) {
        super.didUpdateFocus(in: context, with: coordinator)
        let focused = isFocused
        coordinator.addCoordinatedAnimations { [self] in
            transform = focused ? CGAffineTransform(scaleX: 1.08, y: 1.08) : .identity
            layer.shadowColor = UIColor.black.cgColor
            layer.shadowOpacity = focused ? 0.5 : 0
            layer.shadowRadius = Sizes.of(10)
            layer.shadowOffset = CGSize(width: 0, height: Sizes.of(6))
        }
        layer.borderWidth = focused ? Sizes.of(3) : ringless
        layer.borderColor = (focused ? Palette.title : Palette.lineStrong).cgColor
    }

    private var ringless: CGFloat { backgroundColor == Palette.gold ? 0 : 1 }
    #endif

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
enum Fonts {
    static func title(_ size: CGFloat) -> UIFont {
        GameFonts.font(.josefinSans, size: Sizes.of(size), weight: 700)
    }
    static func heading(_ size: CGFloat) -> UIFont {
        GameFonts.font(.josefinSans, size: Sizes.of(size), weight: 700)
    }
    /// The `Ui` role: the interface text of the dialogs.
    static func text(_ size: CGFloat, weight: CGFloat = 400) -> UIFont {
        GameFonts.font(.josefinSans, size: Sizes.of(size), weight: weight)
    }
    static func mono(_ size: CGFloat) -> UIFont { GameFonts.font(.jetBrainsMono, size: Sizes.of(size)) }
}

/// The colours of the Rust UI (`da-ui-model/src/theme.rs`).
enum Palette {
    /// The game of the files that the player gave: its skin colors the screen.
    static var game: UiGame?

    /// The main color of a game.
    static func accent(of game: UiGame?) -> UIColor {
        UIColor(cgColor: GamePictures.color(0xD9A441, for: game))
    }

    static var background: UIColor { color(0x17130F) }
    static var well: UIColor { color(0x1A1511) }
    static var line: UIColor { color(0x3A2F22) }
    static var lineStrong: UIColor { color(0x4A3B2A) }
    static var dashed: UIColor { color(0x6B5A3E) }
    static var title: UIColor { color(0xF0C46A) }
    static var gold: UIColor { color(0xD9A441) }
    static var text: UIColor { color(0xF2E8D5) }
    static var secondary: UIColor { color(0xBFAE90) }
    static var done: UIColor { color(0x7FAE6A) }
    static var doneText: UIColor { color(0xB9E0A5) }
    static var error: UIColor { color(0xE8826A) }
    static var dropTarget: UIColor { color(0xD9A441, alpha: 0.1) }

    private static func color(_ rgb: UInt32, alpha: CGFloat = 1) -> UIColor {
        UIColor(cgColor: GamePictures.color(rgb, for: game, alpha: alpha))
    }
}
