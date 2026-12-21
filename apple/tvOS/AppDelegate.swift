import UIKit

/// The Apple TV app: one window with the game. The Rust UI draws everything.
@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    var window: UIWindow?
    private let controller = GameViewController()

    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        let window = UIWindow(frame: UIScreen.main.bounds)
        window.rootViewController = controller
        window.makeKeyAndVisible()
        self.window = window
        return true
    }

    func applicationDidBecomeActive(_ application: UIApplication) { controller.setActive(true) }
    func applicationWillResignActive(_ application: UIApplication) { controller.setActive(false) }
    func applicationDidEnterBackground(_ application: UIApplication) { controller.setBackground(true) }
    func applicationWillEnterForeground(_ application: UIApplication) { controller.setBackground(false) }
    func applicationWillTerminate(_ application: UIApplication) { controller.exit() }
}
