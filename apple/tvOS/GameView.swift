import UIKit

/// The view of the game: a `CAMetalLayer` that the Rust UI draws on with the GPU, or a
/// layer with the pictures of the CPU back end. It gives the size of the screen and the
/// safe area of the TV to the Rust UI, in points. The Apple TV has no pointer: the remote
/// and the gamepads come through `PadPoller`.
final class GameView: UIView {
    weak var session: GameSession?
    /// The pictures of the CPU back end, when the GPU cannot draw.
    private let cpuLayer = CALayer()

    override class var layerClass: AnyClass { CAMetalLayer.self }

    /// The layer: `layerClass` makes it a `CAMetalLayer`.
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }

    override init(frame: CGRect) {
        super.init(frame: frame)
        metalLayer.contentsGravity = .center
        metalLayer.isOpaque = true
        // Until the first frame, the layer has no picture, and tvOS shows the screen
        // behind the app through it.
        backgroundColor = .black
        cpuLayer.isHidden = true
        layer.addSublayer(cpuLayer)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("the game view is made in code")
    }

    /// The device pixels for each point of the screen of the view.
    var displayScale: Double {
        let scale = Double(traitCollection.displayScale)
        return scale > 0 ? scale : 1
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

    /// Gives the size, the screen scale and the safe area of the TV to the Rust UI.
    func viewportChanged() {
        guard let session else { return }
        let insets = safeAreaInsets
        session.game.uiSetViewport(
            width: Double(bounds.width), height: Double(bounds.height), scale: displayScale,
            top: Double(insets.top), right: Double(insets.right),
            bottom: Double(insets.bottom), left: Double(insets.left), touch: false)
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
}
