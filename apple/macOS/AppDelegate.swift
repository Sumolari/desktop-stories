import AppKit

/// The macOS app: one window with the game view, and the standard app menu. The Rust UI
/// draws everything else (answer 54 of `docs/ui-rework/decisions/answers-2026-12-10.md`).
final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate,
    NSMenuItemValidation, NSUserInterfaceItemSearching {
    private var window: NSWindow?
    /// The topics of the help file, for the search field of the Help menu.
    private var helpTopics: [UiHelpTopic] = []
    /// The name of the saved place and size of the window. A new default size needs a new
    /// name, else the size of the last run stays.
    private static let frameName = "GameWindow2"
    private var host: GameHost?

    func applicationDidFinishLaunching(_ notification: Notification) {
        prefetchLaunch(textureCache: GameFiles.texturesFolder.path)
        AudioOutput.prepare()
        // One game window: no tab bar and no tab items in the View and Window menus.
        NSWindow.allowsAutomaticWindowTabbing = false
        NSApplication.shared.mainMenu = menu()
        // Files that open the app are here before this function: the files window shows them.
        if filesWindow == nil {
            startOrAsk()
        }
        CloudFiles.shared?.start { [weak self] changes in self?.cloudChanged(changes) }
        if Playtest.folder == nil {
            NSApplication.shared.activate(ignoringOtherApps: true)
        }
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
        run(game, files: files, in: makeGameWindow(), start: .goesOn)
        closeFilesWindow()
    }

    /// Runs `game` in `view`. The search of the help runs on other threads: it stops while
    /// the topics change.
    private func run(_ game: Game, files: GameFiles, in view: GameView, start: GameStart) {
        let host = GameHost(game: game, files: files, view: view, start: start)
        host.changeFiles = { [weak self] in self?.changeFiles() }
        host.playGame = { [weak self] other, start in
            // After the frame that asked.
            DispatchQueue.main.async { self?.playOtherGame(other, start: start) }
        }
        self.host = host
        host.start()
        NSApplication.shared.unregisterUserInterfaceItemSearchHandler(self)
        helpTopics = game.uiHelpTopics()
        NSApplication.shared.registerUserInterfaceItemSearchHandler(self)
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
            ?? (Playtest.folder == nil ? nil : [size.width, size.height])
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
        window.title = "Desktop Stories"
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
    /// Ends the pause of the game under the files sheet.
    private var endFilesPause: () -> Void = {}

    /// The files of the original game are not in the app: the player gives them once (a
    /// drop on the files window or on the app icon, or the file box), and the app keeps a
    /// copy. Closing this window quits the app. When the player changes the files, the window
    /// is a sheet on the game window.
    private func showFilesWindow(error: String? = nil, stored: GameFiles.Stored = .init()) {
        let state = FilesState(
            given: (host == nil ? GameFiles.shown : GameFiles(folder: GameFiles.newFolder)).given, stored: stored, error: error)
        if filesWindow == nil || Palette.game != state.game || filesView?.kind != state.kind {
            Palette.game = state.game
            let view = FilesView(changes: host != nil, state: state)
            view.onUse = { [weak self] urls, game in self?.take(urls, chosen: game) }
            view.onFiles = { [weak self] urls in self?.take(urls) }
            view.onChoose = { [weak self] in self?.chooseFiles() }
            view.onPlay = { [weak self] in
                guard let self else { return }
                if self.host == nil { self.playFirstFiles() } else { self.playNewFiles() }
            }
            view.onCancel = { [weak self] in
                self?.closeFilesWindow()
                self?.endFilesPause()
            }
            let window = filesWindow ?? newFilesWindow(size: view.fittingSize)
            window.contentView = view
            filesWindow = window
            filesView = view
        }
        filesView?.show(state)
        guard let filesWindow else { return }
        if let view = filesView {
            filesWindow.setContentSize(view.fittingSize)
        }
        if host == nil {
            filesWindow.makeKeyAndOrderFront(nil)
        } else if filesWindow.sheetParent == nil {
            window?.beginSheet(filesWindow)
        }
    }

    private func newFilesWindow(size: NSSize) -> NSWindow {
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "Desktop Stories"
        window.appearance = NSAppearance(named: .darkAqua)
        window.isReleasedWhenClosed = false
        window.center()
        return window
    }

    private func closeFilesWindow() {
        if let filesWindow {
            filesWindow.sheetParent?.endSheet(filesWindow)
            filesWindow.close()
        }
        filesWindow = nil
        filesView = nil
        GameFiles.removeNewFiles()
    }

    /// The player wants to give other game files: the game waits under the sheet.
    private func changeFiles() {
        guard filesWindow == nil, let host else { return }
        endFilesPause = host.session.pauseForPanel()
        GameFiles.removeNewFiles()
        showFilesWindow()
    }

    /// Ends the game and starts a new one with the new files, when the game can use them.
    private func playNewFiles() {
        let new = GameFiles(folder: GameFiles.newFolder)
        guard let window, let data = new.data, let program = new.program else { return }
        let game: Game
        do {
            game = try Game(
                daw: try Data(contentsOf: data), exe: try Data(contentsOf: program), firstZone: 0)
            try GameFiles.useNewFiles()
        } catch {
            showFilesWindow(error: Texts.text("apple-files-cannot-read", String(describing: error)))
            return
        }
        replaceGame(with: game, files: GameFiles.find() ?? new, in: window, start: .newWorld)
        closeFilesWindow()
    }

    /// New game with the other game: this game ends with its autosave.
    private func playOtherGame(_ other: UiGame, start: GameStart) {
        guard let window else { return }
        do {
            let (game, files) = try GameFiles.otherGame(other)
            replaceGame(with: game, files: files, in: window, start: start)
        } catch {
            let alert = NSAlert()
            alert.messageText = Texts.text("apple-files-cannot-read", String(describing: error))
            alert.beginSheetModal(for: window)
        }
    }

    private func replaceGame(
        with game: Game, files: GameFiles, in window: NSWindow, start: GameStart
    ) {
        host?.exit()
        let view = GameView(frame: window.contentLayoutRect)
        window.contentView = view
        window.makeFirstResponder(view)
        run(game, files: files, in: view, start: start)
    }

    /// Starts the first game with the files that the player gave, or that iCloud brought.
    private func playFirstFiles() {
        do {
            if GameFiles(folder: GameFiles.newFolder).given.ready {
                try GameFiles.useNewFiles()
            }
            startOrAsk()
        } catch {
            showFilesWindow(error: Texts.text("apple-files-cannot-read", String(describing: error)))
        }
    }

    /// The player gave files or folders: the app keeps the game files in them, and shows
    /// them in the checklist. Play starts the game.
    private func take(_ urls: [URL], chosen: UiGame? = nil) {
        guard host == nil || filesWindow != nil else { return }
        let stored = GameFiles.store(urls, chosen: chosen)
        showFilesWindow(error: stored.problem, stored: stored)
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
    /// project.yml), while the files window shows.
    func application(_ application: NSApplication, open urls: [URL]) {
        take(urls)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    /// iCloud brought other game files: the files window of the first start and Options show
    /// them.
    private func cloudChanged(_ changes: CloudFiles.Changes) {
        guard changes.game else { return }
        if host == nil, filesWindow != nil {
            showFilesWindow()
        }
        host?.session.gameFilesChanged()
    }

    /// The last saves go to iCloud before the app ends, for 5 seconds at most.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let cloud = CloudFiles.shared else { return .terminateNow }
        host?.session.leave()
        var answered = false
        let answer = {
            guard !answered else { return }
            answered = true
            sender.reply(toApplicationShouldTerminate: true)
        }
        cloud.sync(answer)
        DispatchQueue.main.asyncAfter(deadline: .now() + 5, execute: answer)
        return .terminateLater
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
        guard let host, filesWindow == nil else { return false }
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
        let name = "Desktop Stories"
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
