import AppKit

/// The macOS app: one window with the game view, and the standard app menu. The Rust UI
/// draws everything else (answer 54 of `docs/ui-rework/decisions/answers-2026-12-10.md`).
final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private var window: NSWindow?
    private var host: GameHost?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApplication.shared.mainMenu = Self.menu()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1100, height: 720),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false)
        window.title = "Aventuras de Despacho"
        window.collectionBehavior = [.fullScreenPrimary]
        window.delegate = self
        window.setFrameAutosaveName("Game")
        if !window.setFrameUsingName("Game") {
            window.center()
        }
        let view = GameView(frame: window.contentLayoutRect)
        window.contentView = view
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(view)
        self.window = window
        start(view: view)
        NSApplication.shared.activate(ignoringOtherApps: true)
    }

    /// Reads the game files and starts the game, or asks for the files.
    private func start(view: GameView) {
        guard let files = GameFiles.find(), let data = files.data, let program = files.program
        else {
            askForFiles(view: view)
            return
        }
        do {
            let game = try Game(
                daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
            let host = GameHost(game: game, files: files, view: view)
            self.host = host
            host.start()
        } catch {
            let alert = NSAlert()
            alert.messageText = "No se pueden leer los archivos del juego"
            alert.informativeText = "\(error)"
            alert.runModal()
            askForFiles(view: view)
        }
    }

    /// The files of the original game are not in the app: the player chooses them once, and
    /// the app keeps a copy.
    private func askForFiles(view: GameView) {
        let alert = NSAlert()
        alert.messageText = "Faltan los archivos del juego"
        alert.informativeText =
            "Elige desktop.daw (o desktop.da_) y deskadv.exe (o deskadv.ex_), con los sonidos "
            + "y la ayuda de su carpeta."
        alert.addButton(withTitle: "Elegir…")
        alert.addButton(withTitle: "Salir")
        guard alert.runModal() == .alertFirstButtonReturn else {
            NSApplication.shared.terminate(nil)
            return
        }
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        guard panel.runModal() == .OK else {
            NSApplication.shared.terminate(nil)
            return
        }
        _ = GameFiles.store(panel.urls)
        start(view: view)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    func applicationWillTerminate(_ notification: Notification) {
        host?.exit()
    }

    func windowDidBecomeKey(_ notification: Notification) {
        host?.setActive(true)
    }

    func windowDidResignKey(_ notification: Notification) {
        host?.setActive(false)
    }

    func windowDidMiniaturize(_ notification: Notification) {
        host?.setMinimized(true)
    }

    func windowDidDeminiaturize(_ notification: Notification) {
        host?.setMinimized(false)
    }

    /// The standard menus of a Mac app: the app menu (About, Hide, Quit), Edit (for the
    /// paste of a seed), View (full screen) and Window.
    private static func menu() -> NSMenu {
        let name = "Aventuras de Despacho"
        let main = NSMenu()
        func submenu(_ title: String, _ items: [NSMenuItem]) -> NSMenuItem {
            let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            let menu = NSMenu(title: title)
            items.forEach(menu.addItem)
            item.submenu = menu
            main.addItem(item)
            return item
        }
        func item(_ title: String, _ action: Selector?, _ key: String,
                  _ modifiers: NSEvent.ModifierFlags = .command) -> NSMenuItem {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
            item.keyEquivalentModifierMask = modifiers
            return item
        }
        _ = submenu(name, [
            item("Acerca de \(name)",
                 #selector(NSApplication.orderFrontStandardAboutPanel(_:)), ""),
            .separator(),
            item("Ocultar \(name)", #selector(NSApplication.hide(_:)), "h"),
            item("Ocultar otros", #selector(NSApplication.hideOtherApplications(_:)), "h",
                 [.command, .option]),
            item("Mostrar todo", #selector(NSApplication.unhideAllApplications(_:)), ""),
            .separator(),
            item("Salir de \(name)", #selector(NSApplication.terminate(_:)), "q"),
        ])
        _ = submenu("Edición", [
            item("Pegar", #selector(NSText.paste(_:)), "v"),
        ])
        _ = submenu("Visualización", [
            item("Pantalla completa", #selector(NSWindow.toggleFullScreen(_:)), "f",
                 [.command, .control]),
        ])
        let window = submenu("Ventana", [
            item("Minimizar", #selector(NSWindow.performMiniaturize(_:)), "m"),
            item("Zoom", #selector(NSWindow.performZoom(_:)), ""),
        ])
        NSApplication.shared.windowsMenu = window.submenu
        return main
    }
}
