import QuartzCore

/// The pictures of the files screen for the two games: the icons come from the Rust UI, and the
/// lights are as in `game_lights` in `da-ui-model/src/screens/files.rs`.
enum GamePictures {
    private static let games: [UiGame] = [.indianaJones, .yodaStories]
    private static let gold: UInt32 = 0xD9A441
    /// The icons have a box of 24 units.
    private static let units: CGFloat = 24
    private static let gap: CGFloat = 0.4

    /// The color `0xRRGGBB` of the Rust UI in the skin of `game`.
    static func color(_ rgb: UInt32, for game: UiGame?, alpha: CGFloat = 1) -> CGColor {
        color(rgb: skinColor(game: game, rgb: rgb), alpha: alpha)
    }

    private static func color(rgb: UInt32, alpha: CGFloat = 1) -> CGColor {
        let part = { (shift: UInt32) in CGFloat((rgb >> shift) & 0xFF) / 255 }
        return CGColor(
            colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!,
            components: [part(16), part(8), part(0), alpha])!
    }

    /// The icon of `game`, or the icons of the two games side by side, `size` high.
    static func icons(for game: UiGame?, size: CGFloat) -> CALayer {
        let shown = game.map { [$0] } ?? games
        let all = CALayer()
        for (index, game) in shown.enumerated() {
            let icon = CALayer()
            for shape in gameIcon(game: game) {
                let layer = CAShapeLayer()
                layer.path = path(of: shape, scale: size / units)
                layer.fillColor = color(rgb: shape.color)
                icon.addSublayer(layer)
            }
            icon.frame = CGRect(
                x: CGFloat(index) * size * (1 + gap), y: 0, width: size, height: size)
            all.addSublayer(icon)
        }
        all.frame = CGRect(x: 0, y: 0, width: width(for: game, size: size), height: size)
        #if os(macOS)
        all.isGeometryFlipped = true
        #endif
        return all
    }

    static func width(for game: UiGame?, size: CGFloat) -> CGFloat {
        game == nil ? size * (2 + gap) : size
    }

    private static func path(of shape: UiIconShape, scale: CGFloat) -> CGPath {
        let path = CGMutablePath()
        let point = { (at: UiPathPoint) in CGPoint(x: CGFloat(at.x) * scale, y: CGFloat(at.y) * scale) }
        for step in shape.steps {
            switch step {
            case .move(let to): path.move(to: point(to))
            case .line(let to): path.addLine(to: point(to))
            case .curve(let control1, let control2, let to):
                path.addCurve(to: point(to), control1: point(control1), control2: point(control2))
            case .close: path.closeSubpath()
            }
        }
        return path
    }

    /// While the game is not known: a light of each game from its own corner of the screen.
    final class Lights: CALayer {
        private let lights = games.map { game in
            let light = CAGradientLayer()
            light.type = .radial
            light.colors = [
                GamePictures.color(gold, for: game, alpha: 0.28),
                GamePictures.color(gold, for: game, alpha: 0),
            ]
            return light
        }

        override init() {
            super.init()
            lights.forEach(addSublayer)
            #if os(macOS)
            isGeometryFlipped = true
            #endif
        }

        override init(layer: Any) {
            super.init(layer: layer)
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) {
            fatalError("made in code")
        }

        override func layoutSublayers() {
            super.layoutSublayers()
            guard bounds.width > 0, bounds.height > 0 else { return }
            let reach = CGSize(width: 0.6, height: 0.6 * bounds.width / bounds.height)
            for (light, corner) in zip(lights, [CGPoint(x: 0, y: 1), CGPoint(x: 1, y: 0)]) {
                light.frame = bounds
                light.startPoint = corner
                light.endPoint = CGPoint(x: corner.x + reach.width, y: corner.y + reach.height)
            }
        }
    }
}

extension UiGameFiles {
    /// The music of Yoda Stories is in its sound files.
    var musicInSounds: Bool { game == .yodaStories && sounds > 0 }
}

extension UiGame {
    var name: String {
        switch self {
        case .indianaJones: Texts.text("apple-files-game-indy")
        case .yodaStories: Texts.text("apple-files-game-yoda")
        }
    }
}
