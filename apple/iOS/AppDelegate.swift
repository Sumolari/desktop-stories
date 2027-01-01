import UIKit

/// The iOS and iPadOS app: one scene with the game. The Rust UI draws everything.
@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        configurationForConnecting connectingSceneSession: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        if ExternalDisplay.isExternal(connectingSceneSession.role) {
            return ExternalDisplay.configuration(role: connectingSceneSession.role)
        }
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
        let name = "Desktop Stories"
        typealias Game = GameViewController
        func command(_ title: String, _ action: Selector, _ key: String,
                     _ modifiers: UIKeyModifierFlags = .command) -> UIKeyCommand {
            UIKeyCommand(title: title, action: action, input: key, modifierFlags: modifiers)
        }
        builder.replaceChildren(ofMenu: .about) { _ in
            [UICommand(title: Texts.text("apple-about", name), action: #selector(Game.showAbout(_:)))]
        }
        builder.replaceChildren(ofMenu: .preferences) { _ in
            [command(Texts.text("apple-options"), #selector(Game.showOptions(_:)), ",")]
        }
        let game = UIMenu(title: Texts.text("apple-game"), identifier: UIMenu.Identifier("is.llu.desktop-stories.game"), children: [
            UIMenu(options: .displayInline, children: [
                command(Texts.text("apple-new-game"), #selector(Game.newGame(_:)), "n"),
                command(Texts.text("apple-load-game"), #selector(Game.openGame(_:)), "o"),
                command(Texts.text("apple-save-game"), #selector(Game.saveGame(_:)), "s"),
            ]),
            UIMenu(options: .displayInline, children: [
                command(Texts.text("apple-pause"), #selector(Game.pauseGame(_:)), "p"),
                command(Texts.text("apple-resume"), #selector(Game.resumeGame(_:)), "p", [.command, .shift]),
            ]),
        ])
        // The game has no documents and no text: its Game menu takes the place of File,
        // and Format goes.
        builder.replace(menu: .file, with: game)
        builder.remove(menu: .format)
        builder.replaceChildren(ofMenu: .help) { _ in
            [command(Texts.text("apple-app-help", name), #selector(Game.showHelp(_:)), "?")]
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
