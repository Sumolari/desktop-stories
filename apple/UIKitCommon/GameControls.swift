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
func gameTitle(_ text: String) -> NSAttributedString {
    let font = Fonts.title(26)
    let lines = NSMutableParagraphStyle()
    lines.minimumLineHeight = font.pointSize * 1.3
    return NSAttributedString(
        string: text.uppercased(),
        attributes: [.font: font, .foregroundColor: Palette.title, .kern: font.pointSize * 0.1,
                     .paragraphStyle: lines])
}

/// One row of the checklist: a mark, the name, and the state at the right (a file name,
/// a count, NEEDED or Optional).
final class CheckRow: UIView {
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
        let row = UIStackView(arrangedSubviews: [mark, nameLabel, space, value, badge])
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
    init(title: String, primary: Bool) {
        super.init(frame: .zero)
        setAttributedTitle(NSAttributedString(
            string: title.uppercased(),
            attributes: [
                .font: Fonts.heading(16), .kern: Sizes.of(16) * 0.06,
                .foregroundColor: primary ? Palette.background : Palette.text,
            ]),
            for: .normal)
        if primary {
            backgroundColor = Palette.gold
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
