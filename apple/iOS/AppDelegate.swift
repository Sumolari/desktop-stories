import UIKit

/// The iOS and iPadOS app: one scene with the game. The Rust UI draws everything.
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

    /// The menu bar of the iPad (iPadOS 26 and later; earlier, the shortcuts list of ⌘):
    /// the commands and keys of the macOS menus. `GameViewController` serves them.
    override func buildMenu(with builder: UIMenuBuilder) {
        super.buildMenu(with: builder)
        guard builder.system == .main else { return }
        let name = "Aventuras de Despacho"
        typealias Game = GameViewController
        func command(_ title: String, _ action: Selector, _ key: String,
                     _ modifiers: UIKeyModifierFlags = .command) -> UIKeyCommand {
            UIKeyCommand(title: title, action: action, input: key, modifierFlags: modifiers)
        }
        builder.replaceChildren(ofMenu: .about) { _ in
            [UICommand(title: "About \(name)", action: #selector(Game.showAbout(_:)))]
        }
        builder.replaceChildren(ofMenu: .preferences) { _ in
            [command("Options…", #selector(Game.showOptions(_:)), ",")]
        }
        let game = UIMenu(title: "Game", identifier: UIMenu.Identifier("dev.deskadv.app.game"), children: [
            UIMenu(options: .displayInline, children: [
                command("New Game…", #selector(Game.newGame(_:)), "n"),
                command("Load Game…", #selector(Game.openGame(_:)), "o"),
                command("Save Game…", #selector(Game.saveGame(_:)), "s"),
            ]),
            UIMenu(options: .displayInline, children: [
                command("Pause", #selector(Game.pauseGame(_:)), "p"),
                command("Resume", #selector(Game.resumeGame(_:)), "p", [.command, .shift]),
            ]),
        ])
        // The game has no documents and no text: its Game menu takes the place of File,
        // and Format goes.
        builder.replace(menu: .file, with: game)
        builder.remove(menu: .format)
        builder.replaceChildren(ofMenu: .help) { _ in
            [command("\(name) Help", #selector(Game.showHelp(_:)), "?")]
        }
    }
}

/// The window of the game, and the events of the app: the game pauses without the focus,
/// and keeps the profile when the app goes to the background.
final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private let controller = GameViewController()

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession,
               options connectionOptions: UIScene.ConnectionOptions) {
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
