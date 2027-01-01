import CoreGraphics
import Foundation
import ImageIO
import QuartzCore
import UniformTypeIdentifiers
#if canImport(UIKit)
import UIKit
#endif

/// How a game starts. Each start has an autosave.
enum GameStart {
    /// The last game goes on; with none, a new world starts.
    case goesOn
    case newWorld
    /// The world that the player chose in New game for the other game.
    case chosen(UiNewWorld)
    case save(UiChosenSave)
}

/// The part of the game host that is the same on all Apple platforms: it gives the game
/// its files and the profile, starts the Rust UI, plays the sound, reads the gamepads,
/// and runs the frames. The view, the cursor and the requests of the UI stay in the host
/// of each platform, which sets `serveRequests`. All the work is on the main thread,
/// which the Rust UI needs.
final class GameSession {
    let game: Game
    private var audio: AudioOutput?
    private let pads = PadPoller()

    /// MENU of a Siri Remote went down or up as a UIKit press (see `PadPoller.remoteMenu`).
    func setRemoteMenu(_ down: Bool) {
        pads.remoteMenu = down
    }
    private var savedProfileChanges: UInt64
    private var gpu = false
    /// The host serves the requests of the UI: after a frame, and after a menu command.
    var serveRequests: () -> Void = {}

    /// The clock of all game times, in milliseconds.
    static var now: Double { CACurrentMediaTime() * 1000 }

    #if DEBUG
    static let debug = true
    #else
    static let debug = false
    #endif

    /// Debug builds: the benchmark of the arguments (`Bench`), else nil.
    let bench: Bench?
    /// Debug builds: the log of the frame times of `--perf-log`, else nil.
    private let perfLog: PerfLog?
    /// Debug builds: the scripted journal test of `--perf-journal`, else nil.
    private let perfScript: PerfScript?
    /// Tells the Rust UI the languages of the system again when they change.
    private var languageObserver: NSObjectProtocol?

    /// Starts the game and the Rust UI. `touchScreen` tells that the main pointer is a
    /// touch screen, and `finePointer` that the device has a mouse or a trackpad.
    init(game: Game, files: GameFiles, platform: UiPlatform, touchScreen: Bool,
         finePointer: Bool, start: GameStart) {
        self.game = game
        bench = Bench.fromArguments(game: game)
        perfLog = PerfLog.fromArguments(game: game)
        perfScript = PerfScript.fromArguments(game: game)
        // A demo uses the default options.
        let profile = Demo.program == nil
            ? (try? String(contentsOf: GameFiles.profileURL, encoding: .utf8)) ?? "" : ""
        game.loadProfile(text: profile)
        savedProfileChanges = game.profileChanges()
        Self.addFiles(game: game, files: files)
        game.uiStart(
            platform: platform, touchScreen: touchScreen, finePointer: finePointer,
            debug: Self.debug && Playtest.folder == nil && Demo.program == nil)
        // The languages of the system for this app: on iOS the language of the app in
        // Settings comes first.
        game.uiSetSystemLanguages(tags: Locale.preferredLanguages)
        // The game read the data and the program already: no second check of them.
        let read = [files.data, files.program].compactMap { $0?.lastPathComponent.lowercased() }
        Self.tellGameFiles(game: game, files: files, known: Set(read))
        if Demo.program == nil {
            do {
                try game.uiSetSaveFolders(
                    folders: GameFiles.shareFolders,
                    utcOffsetMinutes: Int32(TimeZone.current.secondsFromGMT() / 60))
            } catch {
                print("saves: no folder (\(error))")
            }
        }
        if let folder = Playtest.folder {
            Playtest.keepFullSpeed()
            do {
                try game.playtestStart(folder: folder.path, timeMs: Self.now)
            } catch {
                fatalError("play test: \(error)")
            }
        } else if let program = Demo.program {
            do {
                try game.uiStartProgram(program: program, games: Demo.games, timeMs: Self.now)
            } catch {
                Demo.stop(error)
            }
        } else if let bench {
            bench.start(now: Self.now)
        } else {
            GameFiles.moveKeptGame()
            switch start {
            case .goesOn: game.uiStartGame(goesOn: true, timeMs: Self.now)
            case .newWorld: game.uiStartGame(goesOn: false, timeMs: Self.now)
            case .chosen(let world): game.uiStartChosenWorld(world: world, timeMs: Self.now)
            case .save(let save): game.uiStartChosenSave(save: save, timeMs: Self.now)
            }
        }
        // The output started at launch (`AudioOutput.prepare`): it plays from the first frame.
        audio = AudioOutput.take()
        if audio == nil {
            print("audio: no output")
        }
        audio?.muted = Self.alwaysMuted
        audio?.play(game)
        languageObserver = NotificationCenter.default.addObserver(
            forName: NSLocale.currentLocaleDidChangeNotification, object: nil, queue: .main
        ) { [weak game] _ in
            game?.uiSetSystemLanguages(tags: Locale.preferredLanguages)
        }
    }

    /// Tells the UI the files that the game uses, for Options.
    /// Reads and checks the game files on `filesQueue` (it took 112 ms of the launch on the
    /// Apple TV HD), then tells the game on the main thread. The first frame does not show
    /// them.
    private static func tellGameFiles(game: Game, files: GameFiles, known: Set<String> = []) {
        filesQueue.async {
            let given = files.given(known: known)
            let both = bothGamesStored(folder: GameFiles.storedFolder.path)
            DispatchQueue.main.async {
                game.uiSetBothGames(on: both)
                game.uiSetGameFiles(files: given)
            }
        }
    }

    private static let filesQueue = DispatchQueue(label: "game files", qos: .utility)

    /// Share files changed the game files: Options shows them again. The game uses the new
    /// files at the next start.
    func gameFilesChanged() {
        let files = GameFiles.find() ?? GameFiles(folder: GameFiles.storedFolder)
        Self.tellGameFiles(game: game, files: files)
    }

    /// Gives the game the sound, driver and help files of `files`.
    private static func addFiles(game: Game, files: GameFiles) {
        #if DEBUG
        // Debug builds only: the instruments of the Windows 3.11 and Windows 95
        // synthesizers, which only debug mode can select.
        for name in game.driverFileNames() {
            if let url = files.file(named: name), let bytes = try? Data(contentsOf: url) {
                try? game.addDriverFile(name: name, bytes: bytes)
            }
        }
        #endif
        for name in game.soundFiles() {
            if let url = files.file(named: name), let bytes = try? Data(contentsOf: url) {
                try? game.addSoundFile(name: name, bytes: bytes)
            }
        }
        if let url = files.file(named: game.helpFileName()),
           let bytes = try? Data(contentsOf: url) {
            try? game.addHelpFile(bytes: bytes)
        }
    }

    /// Draws with the GPU on `layer`, at `width × height` device pixels, or with the CPU
    /// when the GPU cannot draw (then show the pixels that `frame` returns).
    func attach(layer: CAMetalLayer, width: UInt32, height: UInt32) {
        let address = UInt64(UInt(bitPattern: Unmanaged.passUnretained(layer).toOpaque()))
        do {
            let choice = try game.uiAttachMetalLayer(layer: address, width: width, height: height)
            print("UI: GPU \(choice)")
            gpu = true
        } catch {
            print("UI: no GPU (\(error)); the CPU draws")
            game.uiUseCpu(reason: "\(error)")
        }
    }

    #if os(iOS)
    /// Draws also on the `layer` of an external display. Gives false when the GPU cannot.
    func attachExternal(layer: CAMetalLayer, width: UInt32, height: UInt32) -> Bool {
        let address = UInt64(UInt(bitPattern: Unmanaged.passUnretained(layer).toOpaque()))
        do {
            try game.uiAttachExternal(layer: address, width: width, height: height)
            return true
        } catch {
            print("UI: no external display (\(error))")
            return false
        }
    }
    #endif

    // MARK: Frames

    /// The first part of a frame: the gamepads, then the frame of the UI. Returns the new
    /// pixels of the CPU back end, if it drew.
    func frame(now: Double) -> UiPixels? {
        bench?.frame(now: now)
        perfLog?.frame(now: now)
        if perfScript?.frame(now: now) != true {
            pads.poll(game: game, timeMs: now)
        }
        guard game.uiFrame(timeMs: now), !gpu else { return nil }
        return game.uiCpuFrame()
    }

    /// The last part of a frame, after the host served the requests: the profile and the
    /// log, and the debug tools.
    func finishFrame(now: Double) {
        keepScreenOn(!paused || game.uiSharesFiles())
        bench?.frameDone()
        perfLog?.frameDone()
        perfScript?.frameDone()
        if game.profileChanges() != savedProfileChanges {
            saveProfile()
        }
        for line in game.takeLog() {
            print(line)
        }
        #if DEBUG
        snapshotIfAsked(now: now)
        probeAudio(now: now)
        #endif
    }

    func setMuted(_ on: Bool) {
        audio?.muted = on || Self.alwaysMuted
    }

    /// Debug builds: `DA_MUTED=1` or the argument `--muted` keeps the sound off for the
    /// whole run, for tests. The sound setting of the game does not change.
    #if DEBUG
    private static let alwaysMuted =
        ProcessInfo.processInfo.environment["DA_MUTED"] == "1"
        || ProcessInfo.processInfo.arguments.contains("--muted")
    #else
    private static let alwaysMuted = false
    #endif

    // MARK: Menu and pause

    /// A command of the app menu or of a key: it does what its button in Options does.
    func menu(_ command: UiMenuCommand) {
        game.uiMenu(command: command, timeMs: Self.now)
        serveRequests()
    }

    var paused: Bool { game.uiPaused() }

    /// Opens the help on a topic that a search of the help found.
    func helpTopic(_ index: UInt32) {
        game.uiHelpTopic(index: index, timeMs: Self.now)
        serveRequests()
    }

    /// The game pauses while a file box shows. The returned block ends that pause, but not
    /// a pause of the player from before the box.
    func pauseForPanel() -> () -> Void {
        let wasPaused = paused
        menu(.pause)
        return { [weak self] in
            if !wasPaused {
                self?.menu(.resume)
            }
        }
    }

    /// The focus loss paused the game: the focus return ends that pause.
    private var pausedByFocusLoss = false

    /// An app without the focus pauses the game. When the app gets the focus again, the
    /// game goes on, but a pause from before the focus loss stays.
    func setActive(_ active: Bool) {
        if !active && !paused {
            menu(.pause)
            pausedByFocusLoss = paused
        } else if active && pausedByFocusLoss {
            pausedByFocusLoss = false
            menu(.resume)
        }
        game.uiFocus(active: active, timeMs: Self.now)
    }

    func setMinimized(_ minimized: Bool) {
        game.setMinimized(minimized: minimized)
    }

    #if os(macOS)
    /// The activity that keeps the display on.
    private var awakeActivity: NSObjectProtocol?
    #endif
    private var screenKeptOn = false

    /// While the game runs, the screen does not dim or sleep; when it pauses, the system
    /// rules apply again.
    private func keepScreenOn(_ on: Bool) {
        guard on != screenKeptOn else { return }
        screenKeptOn = on
        #if os(macOS)
        if on {
            awakeActivity = ProcessInfo.processInfo.beginActivity(
                options: .idleDisplaySleepDisabled, reason: "The game runs")
        } else if let awakeActivity {
            ProcessInfo.processInfo.endActivity(awakeActivity)
            self.awakeActivity = nil
        }
        #else
        UIApplication.shared.isIdleTimerDisabled = on
        #endif
    }

    // MARK: End

    /// Writes the autosave now: iOS and tvOS can stop an app in the background at any time,
    /// with no event before.
    func leave() {
        game.uiLeave(timeMs: Self.now)
    }

    func saveProfile() {
        guard Demo.program == nil else { return }
        try? game.profileText().write(to: GameFiles.profileURL, atomically: true, encoding: .utf8)
        savedProfileChanges = game.profileChanges()
    }

    /// The end of the program: the game ends, and the options stay in the profile.
    func exit() {
        if let languageObserver {
            NotificationCenter.default.removeObserver(languageObserver)
        }
        keepScreenOn(false)
        leave()
        audio?.stop()
        game.exit()
        saveProfile()
    }

    // MARK: Pictures

    /// A picture of a frame (premultiplied RGBA in device pixels).
    static func image(_ frame: UiPixels) -> CGImage? {
        let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue)
        guard let provider = CGDataProvider(data: Data(frame.rgba) as CFData) else {
            return nil
        }
        return CGImage(
            width: Int(frame.width), height: Int(frame.height), bitsPerComponent: 8,
            bitsPerPixel: 32, bytesPerRow: Int(frame.width) * 4,
            space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: info, provider: provider, decode: nil, shouldInterpolate: false,
            intent: .defaultIntent)
    }

    #if DEBUG
    private var started: Double?
    private var snapshotDone = false
    private var lastProbe = 0.0
    /// The environment of the debug tools, read once: each read of
    /// `ProcessInfo.environment` makes the whole table again, too slow for each frame.
    private static let snapshotPath = ProcessInfo.processInfo.environment["DA_SNAPSHOT"]
    private static let snapshotDelay =
        Double(ProcessInfo.processInfo.environment["DA_SNAPSHOT_DELAY"] ?? "") ?? 4000
    private static let probesAudio = ProcessInfo.processInfo.environment["DA_AUDIO_PROBE"] != nil

    /// Debug builds: with `DA_SNAPSHOT=<file.png>`, writes the frame to that file once,
    /// `DA_SNAPSHOT_DELAY` ms (default 4000) after the first frame. The terminal of the
    /// development Mac cannot take screenshots.
    private func snapshotIfAsked(now: Double) {
        guard !snapshotDone, let path = Self.snapshotPath else { return }
        let start = started ?? now
        started = start
        guard now - start >= Self.snapshotDelay else { return }
        snapshotDone = true
        Self.writeSnapshot(of: game, to: path)
    }

    /// Writes the last frame to the PNG file `path`; a path with no `/` at its start is in
    /// Caches, the only folder of a real Apple TV where the app can write.
    static func writeSnapshot(of game: Game, to path: String) {
        let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
        let url = path.hasPrefix("/")
            ? URL(fileURLWithPath: path) : caches.appendingPathComponent(path)
        guard let frame = game.uiSnapshot() else {
            print("UI: no snapshot: the renderer gives no pixels")
            return
        }
        guard let image = image(frame),
              let file = CGImageDestinationCreateWithURL(
                url as CFURL, UTType.png.identifier as CFString, 1, nil)
        else {
            print("UI: no snapshot: \(url.path) cannot be made")
            return
        }
        CGImageDestinationAddImage(file, image, nil)
        print(CGImageDestinationFinalize(file)
            ? "UI: snapshot \(url.path)" : "UI: no snapshot: \(url.path) cannot be written")
    }

    /// Debug builds: with `DA_AUDIO_PROBE`, logs the audio render calls and the loudest
    /// sample each 2 seconds.
    private func probeAudio(now: Double) {
        guard Self.probesAudio, now - lastProbe >= 2000, let audio
        else { return }
        lastProbe = now
        let probe = audio.takeProbe()
        print("audio: \(probe.calls) calls, peak \(probe.peak), muted \(audio.muted)")
    }
    #endif
}
