import AppKit

/// The macOS app: one window with the game view, and the standard app menu. The Rust UI
/// draws everything else (answer 54 of `docs/ui-rework/decisions/answers-2026-12-10.md`).
final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate,
    NSMenuItemValidation, NSUserInterfaceItemSearching {
    private var window: NSWindow?
    /// The topics of the help file, for the search field of the Help menu. Set one time,
    /// on the main thread, before the search handler is registered.
    private var helpTopics: [UiHelpTopic] = []
    /// The name of the saved place and size of the window. A new default size needs a new
    /// name, else the size of the last run stays.
    private static let frameName = "GameWindow2"
    private var host: GameHost?

    func applicationDidFinishLaunching(_ notification: Notification) {
        // One game window: no tab bar and no tab items in the View and Window menus.
        NSWindow.allowsAutomaticWindowTabbing = false
        NSApplication.shared.mainMenu = menu()
        startOrAsk()
        NSApplication.shared.activate(ignoringOtherApps: true)
    }

    /// Starts the game in its window when the game files are there, else shows the files
    /// window. The game window opens only with the game.
    private func startOrAsk() {
        guard host == nil else { return }
        guard let files = GameFiles.find(), let data = files.data, let program = files.program
        else {
            showFilesWindow()
            return
        }
        let game: Game
        do {
            game = try Game(
                daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
        } catch {
            showFilesWindow(error: Texts.text("apple-files-cannot-read", String(describing: error)))
            return
        }
        let view = makeGameWindow()
        let host = GameHost(game: game, files: files, view: view)
        self.host = host
        host.start()
        helpTopics = game.uiHelpTopics()
        NSApplication.shared.registerUserInterfaceItemSearchHandler(self)
        filesWindow?.close()
        filesWindow = nil
        filesView = nil
    }

    /// Makes the game window and its view.
    private func makeGameWindow() -> GameView {
        // At this size the space under the control prompts is the space under the sidebar
        // (16 points; measured with `DA_SNAPSHOT`).
        var size = NSSize(width: 1100, height: 804)
        #if DEBUG
        // Debug builds: `DA_WINDOW_SIZE=1100x740` sets the first size of the window, and
        // the saved size is not used.
        let asked = ProcessInfo.processInfo.environment["DA_WINDOW_SIZE"]?
            .split(separator: "x").compactMap { Double($0) }
        if let asked, asked.count == 2 {
            size = NSSize(width: asked[0], height: asked[1])
        }
        #else
        let asked: [Double]? = nil
        #endif
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false)
        window.title = "Aventuras de Despacho"
        window.collectionBehavior = [.fullScreenPrimary]
        window.delegate = self
        if asked == nil {
            window.setFrameAutosaveName(Self.frameName)
        }
        if asked != nil || !window.setFrameUsingName(Self.frameName) {
            window.center()
        }
        let view = GameView(frame: window.contentLayoutRect)
        window.contentView = view
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(view)
        self.window = window
        return view
    }

    // MARK: Game files

    private var filesWindow: NSWindow?
    private var filesView: FilesView?

    /// The files of the original game are not in the app: the player gives them once (a
    /// drop on the files window or on the app icon, or the file box), and the app keeps a
    /// copy. Closing this window quits the app.
    private func showFilesWindow(error: String? = nil) {
        if filesWindow == nil {
            let view = FilesView()
            view.onFiles = { [weak self] urls in self?.take(urls) }
            view.onChoose = { [weak self] in self?.chooseFiles() }
            view.onPlay = { [weak self] in self?.startOrAsk() }
            let window = NSWindow(
                contentRect: NSRect(origin: .zero, size: view.fittingSize),
                styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
            window.title = "Aventuras de Despacho"
            window.appearance = NSAppearance(named: .darkAqua)
            window.isReleasedWhenClosed = false
            window.contentView = view
            window.center()
            filesWindow = window
            filesView = view
        }
        filesView?.show(GameFiles.given, error: error)
        if let view = filesView {
            filesWindow?.setContentSize(view.fittingSize)
        }
        filesWindow?.makeKeyAndOrderFront(nil)
    }

    /// The player gave files or folders: the app keeps the game files in them, and shows
    /// them in the checklist. Play starts the game.
    private func take(_ urls: [URL]) {
        guard host == nil else { return }
        let copied = GameFiles.store(urls)
        showFilesWindow(error: copied == 0 ? Texts.text("apple-files-none") : nil)
    }

    /// The file box, on the files window. A cancel goes back to the files window.
    private func chooseFiles() {
        guard let window = filesWindow else { return }
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = true
        panel.allowedContentTypes = GameFiles.contentTypes
        panel.message = Texts.text("apple-files-choose-prompt")
        panel.beginSheetModal(for: window) { [weak self] response in
            if response == .OK {
                self?.take(panel.urls)
            }
        }
    }

    /// Files and folders dropped on the app icon (the kinds of CFBundleDocumentTypes in
    /// project.yml), before the game starts.
    func application(_ application: NSApplication, open urls: [URL]) {
        take(urls)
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

    /// The game has one window: its close ends the app.
    func windowWillClose(_ notification: Notification) {
        NSApplication.shared.terminate(nil)
    }

    func windowDidMiniaturize(_ notification: Notification) {
        host?.setMinimized(true)
    }

    func windowDidDeminiaturize(_ notification: Notification) {
        host?.setMinimized(false)
    }

    // MARK: Menu

    @objc private func newGame(_ sender: Any?) { host?.menu(.newGame) }
    @objc private func openGame(_ sender: Any?) { host?.menu(.open) }
    @objc private func saveGame(_ sender: Any?) { host?.menu(.save) }
    @objc private func pauseGame(_ sender: Any?) { host?.menu(.pause) }
    @objc private func resumeGame(_ sender: Any?) { host?.menu(.resume) }
    @objc private func showOptions(_ sender: Any?) { host?.menu(.options) }
    @objc private func showHelp(_ sender: Any?) { host?.menu(.help) }
    @objc private func showAbout(_ sender: Any?) { host?.menu(.about) }

    // MARK: Help search

    /// The search field of the Help menu: topics with the words in their title come
    /// first, then topics with the words in their text.
    func searchForItems(withSearch searchString: String, resultLimit: Int,
                        matchedItemHandler handleMatchedItems: @escaping ([Any]) -> Void) {
        let words = searchString.split(whereSeparator: \.isWhitespace).map(String.init)
        guard !words.isEmpty else {
            handleMatchedItems([])
            return
        }
        func has(_ text: String) -> Bool {
            words.allSatisfy {
                text.range(of: $0, options: [.caseInsensitive, .diacriticInsensitive]) != nil
            }
        }
        let inTitle = helpTopics.filter { has($0.title) }
        let inText = helpTopics.filter { !has($0.title) && has($0.title + " " + $0.text) }
        handleMatchedItems(Array((inTitle + inText).prefix(resultLimit)))
    }

    func localizedTitles(forItem item: Any) -> [String] {
        guard let topic = item as? UiHelpTopic else { return [] }
        return [topic.title]
    }

    func performAction(forItem item: Any) {
        guard let topic = item as? UiHelpTopic else { return }
        DispatchQueue.main.async { [weak self] in
            self?.host?.helpTopic(topic.index)
        }
    }

    func showAllHelpTopics(forSearch searchString: String) {
        DispatchQueue.main.async { [weak self] in
            self?.host?.menu(.help)
        }
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        guard let host else { return false }
        switch item.action {
        case #selector(pauseGame(_:)): return !host.paused
        case #selector(resumeGame(_:)): return host.paused
        default: return true
        }
    }

    /// The menus of the app: the app menu (About and Options of the game, Hide, Quit),
    /// Game (the items of Options and the pause), View (full screen), Window and Help
    /// (with the search of the help file). No Edit menu: the game view pastes on ⌘V.
    private func menu() -> NSMenu {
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
        /// An item that this delegate serves.
        func own(_ title: String, _ action: Selector, _ key: String,
                 _ modifiers: NSEvent.ModifierFlags = .command) -> NSMenuItem {
            let item = item(title, action, key, modifiers)
            item.target = self
            return item
        }
        _ = submenu(name, [
            own(Texts.text("apple-about", name), #selector(showAbout(_:)), ""),
            .separator(),
            own(Texts.text("apple-options"), #selector(showOptions(_:)), ","),
            .separator(),
            item(Texts.text("apple-hide", name), #selector(NSApplication.hide(_:)), "h"),
            item(Texts.text("apple-hide-others"), #selector(NSApplication.hideOtherApplications(_:)), "h",
                 [.command, .option]),
            item(Texts.text("apple-show-all"), #selector(NSApplication.unhideAllApplications(_:)), ""),
            .separator(),
            item(Texts.text("apple-quit-app", name), #selector(NSApplication.terminate(_:)), "q"),
        ])
        _ = submenu(Texts.text("apple-game"), [
            own(Texts.text("apple-new-game"), #selector(newGame(_:)), "n"),
            own(Texts.text("apple-load-game"), #selector(openGame(_:)), "o"),
            own(Texts.text("apple-save-game"), #selector(saveGame(_:)), "s"),
            .separator(),
            own(Texts.text("apple-pause"), #selector(pauseGame(_:)), "p"),
            own(Texts.text("apple-resume"), #selector(resumeGame(_:)), "p", [.command, .shift]),
        ])
        _ = submenu(Texts.text("apple-view"), [
            item(Texts.text("apple-full-screen"), #selector(NSWindow.toggleFullScreen(_:)), "f",
                 [.command, .control]),
        ])
        let window = submenu(Texts.text("apple-window"), [
            item(Texts.text("apple-minimize"), #selector(NSWindow.performMiniaturize(_:)), "m"),
            item(Texts.text("apple-zoom"), #selector(NSWindow.performZoom(_:)), ""),
        ])
        NSApplication.shared.windowsMenu = window.submenu
        let help = submenu(Texts.text("apple-help"), [
            own(Texts.text("apple-app-help", name), #selector(showHelp(_:)), "?"),
        ])
        NSApplication.shared.helpMenu = help.submenu
        return main
    }
}
