import UIKit

/// The Apple TV app: one scene with the game. The Rust UI draws everything. tvOS 27 stops
/// an app that does not use scenes.
@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        configurationForConnecting connectingSceneSession: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(
            name: nil, sessionRole: connectingSceneSession.role)
        configuration.delegateClass = SceneDelegate.self
        return configuration
    }
}

/// The window of the game, and the events of the app: the game pauses without the focus,
/// and keeps the profile and the game when the app goes to the background.
final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private let controller = GameViewController()

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession,
               options connectionOptions: UIScene.ConnectionOptions) {
        prefetchLaunch(textureCache: GameFiles.texturesFolder.path)
        AudioOutput.prepare()
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = controller
        window.makeKeyAndVisible()
        self.window = window
    }

    func sceneDidBecomeActive(_ scene: UIScene) { controller.setActive(true) }
    func sceneWillResignActive(_ scene: UIScene) { controller.setActive(false) }
    func sceneDidEnterBackground(_ scene: UIScene) { controller.setBackground(true) }
    func sceneWillEnterForeground(_ scene: UIScene) { controller.setBackground(false) }
    func sceneDidDisconnect(_ scene: UIScene) { controller.exit() }
}
