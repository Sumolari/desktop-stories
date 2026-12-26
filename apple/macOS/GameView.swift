import AppKit
import QuartzCore

/// The view of the game: a `CAMetalLayer` that the Rust UI draws on with the GPU, or a
/// layer with the pictures of the CPU back end. It gives all its input to the Rust UI in
/// points, with the time of `GameSession.now`.
final class GameView: NSView {
    weak var host: GameHost?
    let metalLayer = CAMetalLayer()
    /// The pictures of the CPU back end, when the GPU cannot draw.
    private let cpuLayer = CALayer()
    private var trackingArea: NSTrackingArea?

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        // A frame shown smaller than the view (after "Continue with smaller tiles") stays
        // in the middle and keeps its shape.
        metalLayer.contentsGravity = .center
        metalLayer.isOpaque = true
        cpuLayer.contentsGravity = .topLeft
        cpuLayer.isHidden = true
        metalLayer.addSublayer(cpuLayer)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("the game view is made in code")
    }

    override func makeBackingLayer() -> CALayer { metalLayer }
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    /// The device pixels for each point of the screen of the view.
    var backingScale: Double { Double(window?.backingScaleFactor ?? 2) }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        metalLayer.contentsScale = CGFloat(backingScale)
        cpuLayer.contentsScale = CGFloat(backingScale)
        host?.viewChanged()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        host?.viewChanged()
    }

    override func layout() {
        super.layout()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        cpuLayer.frame = bounds
        CATransaction.commit()
    }

    /// Shows a frame of the CPU back end (premultiplied RGBA in device pixels) at `scale`.
    func show(cpuFrame frame: UiPixels, scale: Double) {
        guard let image = GameSession.image(frame) else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        cpuLayer.isHidden = false
        cpuLayer.contentsScale = CGFloat(backingScale / scale)
        cpuLayer.contents = image
        CATransaction.commit()
    }

    // MARK: Pointer

    /// The cursor of the UI over the view. A cursor set once with `NSCursor.set()` went
    /// back to the arrow at the next mouse move, as AppKit sets the cursor of the cursor
    /// rects of the view under the mouse: the view keeps its cursor in a cursor rect.
    var cursor: NSCursor = .arrow {
        didSet {
            guard cursor != oldValue else { return }
            window?.invalidateCursorRects(for: self)
            cursor.set()
        }
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: cursor)
    }

    override func cursorUpdate(with event: NSEvent) {
        cursor.set()
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let trackingArea {
            removeTrackingArea(trackingArea)
        }
        let area = NSTrackingArea(
            rect: .zero,
            options: [.mouseMoved, .mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self)
        addTrackingArea(area)
        trackingArea = area
    }

    /// The W3C button of an event: 0 main, 1 middle, 2 secondary.
    private static func button(_ event: NSEvent) -> UInt8 {
        switch event.buttonNumber {
        case 0: return 0
        case 1: return 2
        case 2: return 1
        default: return UInt8(clamping: event.buttonNumber)
        }
    }

    /// The buttons that are down, as the W3C mask (1 main, 2 secondary, 4 middle): the
    /// same bits as `NSEvent.pressedMouseButtons`.
    private static var buttons: UInt8 { UInt8(truncatingIfNeeded: NSEvent.pressedMouseButtons & 7) }

    private func pointer(_ event: NSEvent, _ phase: UiPointerPhase) {
        let point = convert(event.locationInWindow, from: nil)
        host?.game.uiPointer(
            id: 1, kind: .mouse, phase: phase, x: Double(point.x), y: Double(point.y),
            button: Self.button(event), buttons: Self.buttons, timeMs: GameHost.now)
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        pointer(event, .down)
    }

    override func rightMouseDown(with event: NSEvent) { pointer(event, .down) }
    override func otherMouseDown(with event: NSEvent) { pointer(event, .down) }
    override func mouseUp(with event: NSEvent) { pointer(event, .up) }
    override func rightMouseUp(with event: NSEvent) { pointer(event, .up) }
    override func otherMouseUp(with event: NSEvent) { pointer(event, .up) }
    override func mouseMoved(with event: NSEvent) {
        pointer(event, .move)
        cursor.set()
    }
    override func mouseDragged(with event: NSEvent) { pointer(event, .move) }
    override func rightMouseDragged(with event: NSEvent) { pointer(event, .move) }
    override func otherMouseDragged(with event: NSEvent) { pointer(event, .move) }
    override func mouseEntered(with event: NSEvent) { pointer(event, .move) }
    override func mouseExited(with event: NSEvent) { pointer(event, .leave) }

    /// A scroll in W3C directions: a positive `dy` moves the content up. A trackpad gives
    /// points (with the glide of the system after the fingers lift); a mouse wheel gives
    /// lines.
    override func scrollWheel(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        host?.game.uiWheel(
            x: Double(point.x), y: Double(point.y), dx: -Double(event.scrollingDeltaX),
            dy: -Double(event.scrollingDeltaY), lines: !event.hasPreciseScrollingDeltas,
            timeMs: GameHost.now)
    }

    // MARK: Keys

    /// ⌘V: the seed field of New game takes the digits of the text.
    @objc func paste(_ sender: Any?) {
        if let text = NSPasteboard.general.string(forType: .string) {
            host?.game.uiTextEntered(text: text)
        }
    }

    private func key(_ event: NSEvent, code: String, down: Bool, repeating: Bool) {
        let flags = event.modifierFlags
        host?.game.uiKey(
            code: code,
            // AppKit raises an exception for the characters of a modifier key event.
            key: KeyNames.key(
                code: code, characters: event.type == .flagsChanged ? nil : event.characters),
            down: down, repeat: repeating, shift: flags.contains(.shift),
            ctrl: flags.contains(.control), alt: flags.contains(.option),
            meta: flags.contains(.command), timeMs: GameHost.now)
    }

    /// ⌘V pastes: the app has no Edit menu.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if flags == .command, event.charactersIgnoringModifiers == "v" {
            paste(nil)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        guard let code = KeyNames.code(macKeyCode: event.keyCode) else { return }
        key(event, code: code, down: true, repeating: event.isARepeat)
    }

    override func keyUp(with event: NSEvent) {
        guard let code = KeyNames.code(macKeyCode: event.keyCode) else { return }
        key(event, code: code, down: false, repeating: false)
    }

    /// A modifier key went down or up. Each side of a modifier has its own bit in the
    /// flags (the `NX_DEVICE…KEYMASK` values of `IOLLEvent.h`); Caps Lock has the lock state.
    override func flagsChanged(with event: NSEvent) {
        guard let code = KeyNames.code(macKeyCode: event.keyCode) else { return }
        let bits = event.modifierFlags.rawValue
        let down: Bool
        if code == "CapsLock" {
            down = event.modifierFlags.contains(.capsLock)
        } else if let mask = Self.sideMasks[code] {
            down = bits & mask != 0
        } else {
            return
        }
        key(event, code: code, down: down, repeating: false)
    }

    private static let sideMasks: [String: UInt] = [
        "ControlLeft": 0x0001, "ShiftLeft": 0x0002, "ShiftRight": 0x0004, "MetaLeft": 0x0008,
        "MetaRight": 0x0010, "AltLeft": 0x0020, "AltRight": 0x0040, "ControlRight": 0x2000,
    ]
}
