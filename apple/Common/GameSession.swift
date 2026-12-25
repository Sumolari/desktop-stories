import CoreGraphics
import Foundation
import ImageIO
import QuartzCore
import UniformTypeIdentifiers
#if canImport(UIKit)
import UIKit
#endif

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
    /// touch screen, and `finePointer` that the device has a mouse or a trackpad. With
    /// `keepsGame`, the game goes on after the system stops the app (`keepGame`).
    init(game: Game, files: GameFiles, platform: UiPlatform, touchScreen: Bool,
         finePointer: Bool, keepsGame: Bool = false) {
        self.game = game
        bench = Bench.fromArguments(game: game)
        perfLog = PerfLog.fromArguments(game: game)
        perfScript = PerfScript.fromArguments(game: game)
        self.keepsGame = keepsGame && bench == nil && Playtest.folder == nil
        let profile = (try? String(contentsOf: GameFiles.profileURL, encoding: .utf8)) ?? ""
        game.loadProfile(text: profile)
        savedProfileChanges = game.profileChanges()
        Self.addFiles(game: game, files: files)
        game.uiStart(
            platform: platform, touchScreen: touchScreen, finePointer: finePointer,
            debug: Self.debug && Playtest.folder == nil)
        // The languages of the system for this app: on iOS the language of the app in
        // Settings comes first.
        game.uiSetSystemLanguages(tags: Locale.preferredLanguages)
        // The game read the data and the program already: no second check of them.
        let read = [files.data, files.program].compactMap { $0?.lastPathComponent.lowercased() }
        Self.tellGameFiles(game: game, files: files, known: Set(read))
        do {
            try game.uiSetSaveFolders(
                folders: GameFiles.shareFolders,
                utcOffsetMinutes: Int32(TimeZone.current.secondsFromGMT() / 60))
        } catch {
            print("saves: no folder (\(error))")
        }
        if let folder = Playtest.folder {
            Playtest.keepFullSpeed()
            do {
                try game.playtestStart(folder: folder.path, timeMs: Self.now)
            } catch {
                fatalError("play test: \(error)")
            }
        } else if let bench {
            bench.start(now: Self.now)
        } else if self.keepsGame, let bytes = try? Data(contentsOf: Self.keptGameURL) {
            game.openWorld(bytes: bytes, timeMs: Self.now)
            keptBytes = bytes
            print("kept game: opened (\(bytes.count) bytes)")
        } else {
            // The original starts a game in a new world at its start, without a key.
            try? game.startWorld()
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
            DispatchQueue.main.async {
                game.uiSetGameFiles(files: UiGameFiles(
                    data: given.data, program: given.program, sounds: UInt32(given.sounds),
                    music: UInt32(given.music), help: given.help))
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

    // MARK: Frames

    /// The first part of a frame: the gamepads, then the frame of the UI. Returns the new
    /// pixels of the CPU back end, if it drew.
    func frame(now: Double) -> UiPixels? {
        bench?.frame(now: now)
        perfLog?.frame(now: now)
        if perfScript?.frame(now: now) != true {
            pads.poll(game: game, timeMs: now)
        }
        drew = game.uiFrame(timeMs: now)
        guard drew, !gpu else { return nil }
        return game.uiCpuFrame()
    }

    /// The last frame had new pixels.
    private var drew = false

    /// The last part of a frame, after the host served the requests: the profile and the
    /// log, and the debug tools.
    func finishFrame(now: Double) {
        keepScreenOn(!paused)
        keepGame(now: now)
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

    // MARK: Kept game

    /// The game goes on after the system stops the app (not in the original): the app keeps
    /// the world file of "Guardar Mundo" (with the journal) in this file, and opens it at
    /// the next start in place of a new world. iOS can stop an app in the background at
    /// any time, with no event before.
    static var keptGameURL: URL {
        GameFiles.appSupport.appendingPathComponent("kept-game.wld")
    }

    /// The time between two writes of the kept game, in ms.
    private static let keepInterval = 5000.0
    /// The world file takes about 3 ms on the Apple TV HD: a frame with no new pixels and no
    /// scene that waits for the next frame (`uiSceneWaits`) makes it, unless the frames drew
    /// for this long.
    private static let keepLatest = 3 * keepInterval
    private let keepsGame: Bool
    private var lastKeep = -Double.infinity
    private var keptBytes: Data?
    /// The writes of the kept game in play: a write on the main thread took a frame on the
    /// Apple TV HD.
    private static let keepQueue = DispatchQueue(label: "kept game", qos: .utility)

    /// Keeps the world file every `keepInterval`, and at once with `once` (when the app
    /// goes to the background or ends: then the write is done before the return). The game
    /// cannot be saved at all times (a speech, a zone change, the end of a world): then the
    /// last kept file stays.
    func keepGame(now: Double, at once: Bool = false) {
        // The first frames of a world are slow already; the world is new or just read.
        if lastKeep == -Double.infinity && !once {
            lastKeep = now
            return
        }
        let idle = !drew && !game.uiSceneWaits()
        let due = (idle && now - lastKeep >= Self.keepInterval) || now - lastKeep >= Self.keepLatest
        guard keepsGame, once || due else { return }
        lastKeep = now
        guard let bytes = game.worldFileNow(), bytes != keptBytes else { return }
        keptBytes = bytes
        let write = {
            do {
                try bytes.write(to: Self.keptGameURL, options: .atomic)
            } catch {
                print("kept game: not written (\(error))")
            }
        }
        if once {
            Self.keepQueue.sync(execute: write)
        } else {
            Self.keepQueue.async(execute: write)
        }
    }

    func saveProfile() {
        try? game.profileText().write(to: GameFiles.profileURL, atomically: true, encoding: .utf8)
        savedProfileChanges = game.profileChanges()
    }

    /// The end of the program: the game ends, and the options stay in the profile.
    func exit() {
        if let languageObserver {
            NotificationCenter.default.removeObserver(languageObserver)
        }
        keepScreenOn(false)
        keepGame(now: Self.now, at: true)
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
        guard now - start >= Self.snapshotDelay, let frame = game.uiSnapshot() else { return }
        snapshotDone = true
        guard let image = Self.image(frame),
              let file = CGImageDestinationCreateWithURL(
                URL(fileURLWithPath: path) as CFURL, UTType.png.identifier as CFString, 1, nil)
        else { return }
        CGImageDestinationAddImage(file, image, nil)
        print(CGImageDestinationFinalize(file) ? "UI: snapshot \(path)" : "UI: no snapshot")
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
