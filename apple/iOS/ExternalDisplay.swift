import UIKit

/// The game on a display that is connected with a cable or AirPlay. The Rust UI draws on its
/// layer: a copy of the game for the play by touch, and the full UI while a gamepad plays.
/// Without it the system mirrors the device.
final class ExternalDisplay {
    static let shared = ExternalDisplay()

    /// The display came, went, or has a new size.
    var onChange: () -> Void = {}

    fileprivate(set) var view: ExternalView? {
        didSet { onChange() }
    }

    /// The highest refresh rate of the display.
    var maximumFrameRate: Float? {
        view?.window.map { Float($0.screen.maximumFramesPerSecond) }
    }

    /// From iOS 27 the system makes the scene of the display only for an app that registers
    /// it. Earlier systems ask `AppDelegate` for the configuration.
    static func register(on controller: UIViewController) {
        if #available(iOS 27.0, *) {
            _ = controller.registerSceneAccessory(
                .externalNonInteractive(sceneConfiguration: configuration(
                    role: .windowExternalDisplayNonInteractive)))
        }
    }

    static func configuration(role: UISceneSession.Role) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: nil, sessionRole: role)
        configuration.delegateClass = ExternalSceneDelegate.self
        return configuration
    }

    static func isExternal(_ role: UISceneSession.Role) -> Bool {
        if #available(iOS 16.0, *) {
            return role == .windowExternalDisplayNonInteractive
        }
        return role == .windowExternalDisplay
    }

    /// The window goes, and the system mirrors the device: the GPU cannot draw there.
    func mirrorDevice() {
        view?.window?.isHidden = true
    }
}

final class ExternalSceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession,
               options connectionOptions: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        let controller = UIViewController()
        let view = ExternalView()
        controller.view = view
        window.rootViewController = controller
        window.isHidden = false
        window.layoutIfNeeded()
        self.window = window
        ExternalDisplay.shared.view = view
    }

    func sceneDidDisconnect(_ scene: UIScene) {
        if ExternalDisplay.shared.view?.window === window {
            ExternalDisplay.shared.view = nil
        }
        window = nil
    }
}

/// The layer of the external display.
final class ExternalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }

    private var shownSize: CGSize = .zero

    /// The size of the view in device pixels.
    var drawableSize: (UInt32, UInt32) {
        let scale = contentScaleFactor
        return (
            UInt32(max(1, (bounds.width * scale).rounded())),
            UInt32(max(1, (bounds.height * scale).rounded()))
        )
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        metalLayer.contentsGravity = .center
        metalLayer.isOpaque = true
        backgroundColor = .black
        if let screen = window?.screen {
            contentScaleFactor = screen.nativeScale
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.size != shownSize else { return }
        shownSize = bounds.size
        if ExternalDisplay.shared.view === self {
            ExternalDisplay.shared.onChange()
        }
    }
}
