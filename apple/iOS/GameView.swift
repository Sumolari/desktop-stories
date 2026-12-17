import UIKit

/// The view of the game: a `CAMetalLayer` that the Rust UI draws on with the GPU, or a
/// layer with the pictures of the CPU back end. It gives the size of the screen part, the
/// safe area and all its pointer input to the Rust UI, in points.
final class GameView: UIView {
    weak var session: GameSession?
    /// The pictures of the CPU back end, when the GPU cannot draw.
    private let cpuLayer = CALayer()
    /// The current input is touch (the layout of the UI changes with it).
    private var touchInput = true
    /// The button of each pointer that is down, for its release.
    private var pressed: [UInt64: UInt8] = [:]

    override class var layerClass: AnyClass { CAMetalLayer.self }

    /// The layer: `layerClass` makes it a `CAMetalLayer`.
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        // A frame shown smaller than the view (after "Continue with smaller tiles") stays
        // in the middle and keeps its shape.
        metalLayer.contentsGravity = .center
        metalLayer.isOpaque = true
        cpuLayer.isHidden = true
        layer.addSublayer(cpuLayer)
        addGestureRecognizer(UIHoverGestureRecognizer(target: self, action: #selector(hover)))
        let scroll = UIPanGestureRecognizer(target: self, action: #selector(scroll))
        // Only the scrolls of a trackpad or a mouse wheel, not the touches.
        scroll.allowedScrollTypesMask = .all
        scroll.allowedTouchTypes = []
        addGestureRecognizer(scroll)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("the game view is made in code")
    }

    /// The device pixels for each point of the screen of the view.
    var displayScale: Double {
        let scale = Double(traitCollection.displayScale)
        return scale > 0 ? scale : 2
    }

    /// The size of the view in device pixels.
    var drawableSize: (UInt32, UInt32) {
        (
            UInt32(max(1, (Double(bounds.width) * displayScale).rounded())),
            UInt32(max(1, (Double(bounds.height) * displayScale).rounded()))
        )
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        contentScaleFactor = CGFloat(displayScale)
        viewportChanged()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        viewportChanged()
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        viewportChanged()
    }

    override func traitCollectionDidChange(_ previous: UITraitCollection?) {
        super.traitCollectionDidChange(previous)
        if previous?.displayScale != traitCollection.displayScale {
            contentScaleFactor = CGFloat(displayScale)
            viewportChanged()
        }
    }

    /// Gives the size, the screen scale, the safe area and the input kind to the Rust UI.
    func viewportChanged() {
        guard let session else { return }
        let insets = safeAreaInsets
        session.game.uiSetViewport(
            width: Double(bounds.width), height: Double(bounds.height), scale: displayScale,
            top: Double(insets.top), right: Double(insets.right),
            bottom: Double(insets.bottom), left: Double(insets.left), touch: touchInput)
    }

    /// Shows a frame of the CPU back end (premultiplied RGBA in device pixels) at `scale`,
    /// at the top left of the view.
    func show(cpuFrame frame: UiPixels, scale: Double) {
        guard let image = GameSession.image(frame) else { return }
        let points = scale / displayScale
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        cpuLayer.isHidden = false
        cpuLayer.frame = CGRect(
            x: 0, y: 0, width: Double(frame.width) * points, height: Double(frame.height) * points)
        cpuLayer.contents = image
        CATransaction.commit()
    }

    // MARK: Pointer

    /// The id of the mouse: the hover, the clicks and the scrolls of a mouse or a trackpad
    /// are one pointer.
    private static let mouse: UInt64 = 1

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        send(touches, event, .down)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        send(touches, event, .move)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        send(touches, event, .up)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        send(touches, event, .cancel)
    }

    /// Touches of a finger, an Apple Pencil, or a mouse or trackpad (an indirect pointer:
    /// with `UIApplicationSupportsIndirectInputEvents`). UIKit keeps one `UITouch` object
    /// for each touch from its start to its end, so the object gives the pointer id.
    private func send(_ touches: Set<UITouch>, _ event: UIEvent?, _ phase: UiPointerPhase) {
        guard let session else { return }
        for touch in touches {
            let kind: UiPointerKind
            let id: UInt64
            switch touch.type {
            case .indirectPointer:
                kind = .mouse
                id = Self.mouse
            case .pencil:
                kind = .pen
                id = UInt64(UInt(bitPattern: ObjectIdentifier(touch).hashValue))
            default:
                kind = .touch
                id = UInt64(UInt(bitPattern: ObjectIdentifier(touch).hashValue))
            }
            if phase == .down {
                setTouchInput(kind != .mouse)
            }
            // The W3C button that changed (0 main, 2 secondary) and the mask of the buttons
            // that are down (1 main, 2 secondary).
            var button: UInt8 = 0
            var buttons: UInt8 = 0
            switch phase {
            case .down:
                button = kind == .mouse && event?.buttonMask.contains(.secondary) == true ? 2 : 0
                pressed[id] = button
                buttons = button == 2 ? 2 : 1
            case .move:
                buttons = pressed[id].map { $0 == 2 ? 2 : 1 } ?? 0
            default:
                button = pressed.removeValue(forKey: id) ?? 0
            }
            let point = touch.location(in: self)
            session.game.uiPointer(
                id: id, kind: kind, phase: phase, x: Double(point.x), y: Double(point.y),
                button: button, buttons: buttons, timeMs: GameSession.now)
        }
    }

    /// A mouse, a trackpad or an Apple Pencil over the view, without a press. The hover of
    /// a pen acts as a mouse (answer 62 of `docs/ui-rework/decisions/answers-2026-12-10.md`).
    @objc private func hover(_ recognizer: UIHoverGestureRecognizer) {
        guard let session else { return }
        let phase: UiPointerPhase
        switch recognizer.state {
        case .began, .changed: phase = .move
        case .ended, .cancelled, .failed: phase = .leave
        default: return
        }
        let point = recognizer.location(in: self)
        session.game.uiPointer(
            id: Self.mouse, kind: .mouse, phase: phase, x: Double(point.x), y: Double(point.y),
            button: 0, buttons: 0, timeMs: GameSession.now)
    }

    /// A scroll of a trackpad or a mouse wheel, in points, in W3C directions: a positive
    /// `dy` moves the content up.
    @objc private func scroll(_ recognizer: UIPanGestureRecognizer) {
        guard let session, recognizer.state == .began || recognizer.state == .changed
        else { return }
        let move = recognizer.translation(in: self)
        recognizer.setTranslation(.zero, in: self)
        let point = recognizer.location(in: self)
        session.game.uiWheel(
            x: Double(point.x), y: Double(point.y), dx: -Double(move.x), dy: -Double(move.y),
            lines: false, timeMs: GameSession.now)
    }

    private func setTouchInput(_ on: Bool) {
        guard touchInput != on else { return }
        touchInput = on
        viewportChanged()
    }
}
