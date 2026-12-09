import QuartzCore
import SwiftUI

#if os(macOS)
import AppKit
typealias PlatformView = NSView
#else
import UIKit
typealias PlatformView = UIView
#endif

/// Shows the pictures of the game in a view of any size: the picture keeps its shape,
/// with black bars, and its pixels stay sharp. When the view has room for it, each game
/// pixel is a whole number of screen pixels. The view gives the pointer and key input of
/// the player to the model, with the pointer at pixels of the picture.
final class PictureSurface {
    weak var model: GameModel?
    let view: SurfaceView
    private var pictureSize = CGSize(width: 1, height: 1)

    /// The picture covers the pointer: an item is carried.
    var hidesCursor = false {
        didSet {
            if hidesCursor != oldValue { view.updateCursor() }
        }
    }

    init() {
        view = SurfaceView()
        view.surface = self
    }

    func show(_ picture: Picture) {
        guard let image = Self.image(from: picture) else { return }
        let size = CGSize(width: Int(picture.width), height: Int(picture.height))
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        view.imageLayer.contents = image
        if size != pictureSize {
            pictureSize = size
            view.placeImage()
        }
        CATransaction.commit()
    }

    /// The place of the picture in a view of size `bounds`, in points; `scale` is the
    /// number of screen pixels in a point.
    func imageFrame(in bounds: CGRect, scale: CGFloat) -> CGRect {
        let fit = min(bounds.width / pictureSize.width, bounds.height / pictureSize.height)
        var pointsPerPixel = fit
        let screenPixels = fit * scale
        if screenPixels >= 1 {
            pointsPerPixel = screenPixels.rounded(.down) / scale
        }
        let width = pictureSize.width * pointsPerPixel
        let height = pictureSize.height * pointsPerPixel
        return CGRect(
            x: ((bounds.width - width) / 2).rounded(.down),
            y: ((bounds.height - height) / 2).rounded(.down),
            width: width, height: height)
    }

    /// The picture pixel at a point of the view (top left origin), or none out of it.
    func pixel(at point: CGPoint, in bounds: CGRect, scale: CGFloat) -> (Int32, Int32)? {
        let frame = imageFrame(in: bounds, scale: scale)
        guard frame.contains(point), frame.width > 0 else { return nil }
        let x = (point.x - frame.minX) * pictureSize.width / frame.width
        let y = (point.y - frame.minY) * pictureSize.height / frame.height
        return (Int32(x.rounded(.down)), Int32(y.rounded(.down)))
    }

    func pointer(_ kind: PointerKind, at point: CGPoint) {
        guard let model else { return }
        guard let (x, y) = pixel(at: point, in: view.bounds, scale: view.screenScale) else {
            model.pointer(.leave, x: 0, y: 0)
            return
        }
        model.pointer(kind, x: x, y: y)
    }

    static func image(from picture: Picture) -> CGImage? {
        guard let provider = CGDataProvider(data: picture.rgba as CFData) else { return nil }
        return CGImage(
            width: Int(picture.width), height: Int(picture.height),
            bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: Int(picture.width) * 4,
            space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
            provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }
}

/// The SwiftUI view of a [`PictureSurface`].
struct SurfaceRepresentable {
    let surface: PictureSurface
}

#if os(macOS)
extension SurfaceRepresentable: NSViewRepresentable {
    func makeNSView(context: Context) -> SurfaceView { surface.view }
    func updateNSView(_ view: SurfaceView, context: Context) {}
}
#else
extension SurfaceRepresentable: UIViewRepresentable {
    func makeUIView(context: Context) -> SurfaceView { surface.view }
    func updateUIView(_ view: SurfaceView, context: Context) {}
}
#endif

final class SurfaceView: PlatformView {
    weak var surface: PictureSurface?
    let imageLayer = CALayer()

    var screenScale: CGFloat {
        #if os(macOS)
        window?.backingScaleFactor ?? 2
        #else
        window?.screen.scale ?? UIScreen.main.scale
        #endif
    }

    func placeImage() {
        guard let surface else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let frame = surface.imageFrame(in: bounds, scale: screenScale)
        #if os(macOS)
        // The layer of an unflipped view has its origin at the bottom left.
        imageLayer.frame = CGRect(
            x: frame.minX, y: bounds.height - frame.maxY, width: frame.width,
            height: frame.height)
        #else
        imageLayer.frame = frame
        #endif
        CATransaction.commit()
    }

    private func setUpLayer(_ layer: CALayer) {
        layer.backgroundColor = CGColor(gray: 0, alpha: 1)
        imageLayer.magnificationFilter = .nearest
        imageLayer.minificationFilter = .trilinear
        imageLayer.contentsGravity = .resize
        layer.addSublayer(imageLayer)
    }

    #if os(macOS)
    private var cursorHidden = false
    private var trackingArea: NSTrackingArea?

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        setUpLayer(layer!)
    }

    required init?(coder: NSCoder) { nil }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    override func layout() {
        super.layout()
        placeImage()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        placeImage()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        window?.makeFirstResponder(self)
        window?.acceptsMouseMovedEvents = true
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let trackingArea { removeTrackingArea(trackingArea) }
        let area = NSTrackingArea(
            rect: bounds, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow],
            owner: self)
        addTrackingArea(area)
        trackingArea = area
    }

    func updateCursor() {
        let hide = surface?.hidesCursor ?? false
        if hide && !cursorHidden {
            NSCursor.hide()
        } else if !hide && cursorHidden {
            NSCursor.unhide()
        }
        cursorHidden = hide
    }

    private func point(_ event: NSEvent) -> CGPoint {
        convert(event.locationInWindow, from: nil)
    }

    override func mouseMoved(with event: NSEvent) { surface?.pointer(.move, at: point(event)) }
    override func mouseDragged(with event: NSEvent) { surface?.pointer(.move, at: point(event)) }
    override func rightMouseDragged(with event: NSEvent) {
        surface?.pointer(.move, at: point(event))
    }
    override func mouseExited(with event: NSEvent) {
        surface?.model?.pointer(.leave, x: 0, y: 0)
    }
    override func mouseDown(with event: NSEvent) {
        surface?.pointer(.move, at: point(event))
        surface?.pointer(.primaryDown, at: point(event))
    }
    override func mouseUp(with event: NSEvent) { surface?.pointer(.primaryUp, at: point(event)) }
    override func rightMouseDown(with event: NSEvent) {
        surface?.pointer(.move, at: point(event))
        surface?.pointer(.secondaryDown, at: point(event))
    }
    override func rightMouseUp(with event: NSEvent) {
        surface?.pointer(.secondaryUp, at: point(event))
    }

    override func keyDown(with event: NSEvent) {
        if !key(event, down: true) { super.keyDown(with: event) }
    }

    override func keyUp(with event: NSEvent) {
        if !key(event, down: false) { super.keyUp(with: event) }
    }

    /// Shift, Control, Option and Command come as flag changes, not as key events.
    override func flagsChanged(with event: NSEvent) {
        guard let code = KeyNames.code(macKeyCode: event.keyCode) else { return }
        let flag: NSEvent.ModifierFlags
        switch code {
        case "ShiftLeft", "ShiftRight": flag = .shift
        case "ControlLeft", "ControlRight": flag = .control
        case "AltLeft", "AltRight": flag = .option
        default: flag = .command
        }
        surface?.model?.key(code: code, key: "", down: event.modifierFlags.contains(flag))
    }

    private func key(_ event: NSEvent, down: Bool) -> Bool {
        guard let code = KeyNames.code(macKeyCode: event.keyCode) else { return false }
        // Command shortcuts are for the menus of the app.
        if event.modifierFlags.contains(.command) { return false }
        let text = event.charactersIgnoringModifiers ?? ""
        return surface?.model?.key(code: code, key: text, down: down) ?? false
    }
    #else
    init() {
        super.init(frame: .zero)
        setUpLayer(layer)
        isMultipleTouchEnabled = false
        #if os(iOS)
        addGestureRecognizer(UIHoverGestureRecognizer(target: self, action: #selector(hover)))
        #endif
    }

    required init?(coder: NSCoder) { nil }

    override var canBecomeFirstResponder: Bool { true }

    override func layoutSubviews() {
        super.layoutSubviews()
        placeImage()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        placeImage()
        becomeFirstResponder()
    }

    func updateCursor() {}

    #if os(iOS)
    /// The pointer of a mouse or trackpad of an iPad.
    @objc private func hover(_ recognizer: UIHoverGestureRecognizer) {
        switch recognizer.state {
        case .began, .changed: surface?.pointer(.move, at: recognizer.location(in: self))
        case .ended, .cancelled: surface?.model?.pointer(.leave, x: 0, y: 0)
        default: break
        }
    }
    #endif

    private func isSecondary(_ event: UIEvent?) -> Bool {
        #if os(iOS)
        if let event, event.buttonMask.contains(.secondary) { return true }
        #endif
        return false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let touch = touches.first else { return }
        let point = touch.location(in: self)
        surface?.pointer(.move, at: point)
        surface?.pointer(isSecondary(event) ? .secondaryDown : .primaryDown, at: point)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let touch = touches.first else { return }
        surface?.pointer(.move, at: touch.location(in: self))
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let touch = touches.first else { return }
        surface?.pointer(isSecondary(event) ? .secondaryUp : .primaryUp, at: touch.location(in: self))
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        touchesEnded(touches, with: event)
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let unused = presses.filter { !press($0, down: true) }
        if !unused.isEmpty { super.pressesBegan(unused, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let unused = presses.filter { !press($0, down: false) }
        if !unused.isEmpty { super.pressesEnded(unused, with: event) }
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let unused = presses.filter { !press($0, down: false) }
        if !unused.isEmpty { super.pressesCancelled(unused, with: event) }
    }

    /// A key of a keyboard, or a button of the Apple TV remote. Returns whether the game
    /// uses it.
    private func press(_ press: UIPress, down: Bool) -> Bool {
        guard let model = surface?.model else { return false }
        if let key = press.key, let code = KeyNames.code(hidUsage: key.keyCode.rawValue) {
            if key.modifierFlags.contains(.command) { return false }
            return model.key(code: code, key: key.charactersIgnoringModifiers, down: down)
        }
        // The remote: the arrows walk, the center button attacks and closes texts, and
        // Play/Pause is Enter. Menu goes to the system.
        let names: (String, String)?
        switch press.type {
        case .upArrow: names = ("ArrowUp", "")
        case .downArrow: names = ("ArrowDown", "")
        case .leftArrow: names = ("ArrowLeft", "")
        case .rightArrow: names = ("ArrowRight", "")
        case .select: names = ("Space", " ")
        case .playPause: names = ("Enter", "")
        default: names = nil
        }
        guard let (code, text) = names else { return false }
        return model.key(code: code, key: text, down: down)
    }
    #endif
}
