import Foundation
#if canImport(UIKit)
import UIKit
#endif

/// Debug builds: the benchmark of the Apple apps, as `?bench` of the web page. The scripted
/// player (`da_frontend::Autoplay`) plays each benchmark seed for some seconds. The app
/// measures each frame (the time between two frames and the work of the frame) and, each
/// second, the CPU time of the process, its memory, the battery and the heat; and the mean
/// time of each part of a frame in the Rust core (`Game.uiTiming`). At the end it
/// writes `Documents/bench-<label>.json` (on tvOS `Library/Caches`) and logs the summary. Arguments:
/// - `--bench`: run the benchmark in place of a game;
/// - `--bench-seconds N`: the seconds of each seed (default 60);
/// - `--bench-label NAME`: the name of the result file (default `run`);
/// - `--fps N`: the highest frame rate that the app asks for (`GameViewController`).
final class Bench {
    private let game: Game
    private let seconds: Double
    private let label: String
    private var index: UInt32 = 0
    private var seed: Int32 = 0
    private var seedStart = 0.0
    private var frameStart: Double?
    private var intervals: [Double] = []
    private var work: [Double] = []
    private var samples: [Sample] = []
    private var lastSample: (wall: Double, cpu: Double)?
    private var results: [[String: Any]] = []
    private var started = Date()
    private var done = false

    private init(game: Game, seconds: Double, label: String) {
        self.game = game
        self.seconds = seconds
        self.label = label
    }

    /// The benchmark that the arguments ask for, or nil.
    static func fromArguments(game: Game) -> Bench? {
        #if DEBUG
        guard ProcessInfo.processInfo.arguments.contains("--bench") else { return nil }
        return Bench(
            game: game, seconds: Double(argument("--bench-seconds") ?? "") ?? 60,
            label: argument("--bench-label") ?? "run")
        #else
        return nil
        #endif
    }

    /// Debug builds: the value after the argument `name`.
    static func argument(_ name: String) -> String? {
        #if DEBUG
        let arguments = ProcessInfo.processInfo.arguments
        guard let at = arguments.firstIndex(of: name), at + 1 < arguments.count else {
            return nil
        }
        return arguments[at + 1]
        #else
        return nil
        #endif
    }

    /// Debug builds: the highest frame rate of `--fps`.
    static var maximumFrameRate: Float? { argument("--fps").flatMap(Float.init) }

    func start(now: Double) {
        #if os(iOS)
        UIDevice.current.isBatteryMonitoringEnabled = true
        #endif
        started = Date()
        startSeed(now: now)
    }

    private func startSeed(now: Double) {
        do {
            seed = try game.benchStart(index: index)
        } catch {
            print("bench: seed \(index) does not start: \(error)")
            finish()
            return
        }
        print("bench: seed \(index + 1) of \(game.benchSeedCount()) (\(seed))")
        _ = game.uiTiming()
        seedStart = now
        frameStart = nil
        intervals = []
        work = []
        samples = []
        lastSample = nil
    }

    /// The start of a frame.
    func frame(now: Double) {
        guard !done else { return }
        if let frameStart {
            intervals.append(now - frameStart)
        }
        frameStart = now
        if lastSample.map({ now - $0.wall >= 1000 }) ?? true {
            sample(now: now)
        }
        if now - seedStart >= seconds * 1000 {
            results.append(summary(now: now))
            index += 1
            if index < game.benchSeedCount() {
                startSeed(now: now)
            } else {
                finish()
            }
        }
    }

    /// The end of the work of a frame.
    func frameDone() {
        guard !done, let frameStart else { return }
        work.append(GameSession.now - frameStart)
    }

    // MARK: Measures

    private struct Sample {
        /// The share of one CPU core that the process used since the last sample, in %.
        let cpu: Double
        let memoryMB: Double
        let thermal: Int
        let battery: Float
    }

    private func sample(now: Double) {
        let cpu = Double(clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID)) / 1_000_000
        if let last = lastSample, now > last.wall {
            samples.append(Sample(
                cpu: (cpu - last.cpu) / (now - last.wall) * 100,
                memoryMB: Double(Self.footprint()) / 1_048_576,
                thermal: ProcessInfo.processInfo.thermalState.rawValue,
                battery: Self.battery))
        }
        lastSample = (now, cpu)
    }

    /// The memory of the process that the system counts for it (`phys_footprint`, as the
    /// memory gauge of Xcode), in bytes.
    private static func footprint() -> UInt64 {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(
            MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        return result == KERN_SUCCESS ? info.phys_footprint : 0
    }

    /// The battery level from 0 to 1, or -1 when unknown. iOS 27 gives it in steps of 0.05.
    private static var battery: Float {
        #if os(iOS)
        return UIDevice.current.batteryLevel
        #else
        return -1
        #endif
    }

    private static func percentile(_ sorted: [Double], _ part: Double) -> Double {
        guard !sorted.isEmpty else { return 0 }
        return sorted[min(sorted.count - 1, Int(Double(sorted.count) * part))]
    }

    private static func round(_ value: Double) -> Double { (value * 100).rounded() / 100 }

    /// The frame-interval buckets in ms of the web benchmark: up to 120 Hz, 60 Hz, 30 Hz,
    /// and slower.
    private static let buckets = [9.2, 17.5, 34]

    private func summary(now: Double) -> [String: Any] {
        let sortedIntervals = intervals.sorted()
        let sortedWork = work.sorted()
        var histogram = [Int](repeating: 0, count: Self.buckets.count + 1)
        for interval in intervals {
            histogram[Self.buckets.firstIndex { interval <= $0 } ?? Self.buckets.count] += 1
        }
        let elapsed = (now - seedStart) / 1000
        let p99 = Self.percentile(sortedIntervals, 0.99)
        func mean(_ values: [Double]) -> Double {
            values.isEmpty ? 0 : values.reduce(0, +) / Double(values.count)
        }
        var stats: Any = [String: Any]()
        if let data = game.benchStats().data(using: .utf8),
           let json = try? JSONSerialization.jsonObject(with: data) {
            stats = json
        }
        let summary: [String: Any] = [
            "seed": seed,
            "seconds": Self.round(elapsed),
            "frames": intervals.count + 1,
            "fps": Self.round(Double(intervals.count + 1) / elapsed),
            "low1_fps": Self.round(p99 > 0 ? 1000 / p99 : 0),
            "interval_ms": [
                "p50": Self.round(Self.percentile(sortedIntervals, 0.5)),
                "p95": Self.round(Self.percentile(sortedIntervals, 0.95)),
                "p99": Self.round(p99),
                "max": Self.round(sortedIntervals.last ?? 0),
            ],
            "histogram": [
                "le120hz": histogram[0], "le60hz": histogram[1], "le30hz": histogram[2],
                "slower": histogram[3],
            ],
            "work_ms": [
                "mean": Self.round(mean(work)),
                "p50": Self.round(Self.percentile(sortedWork, 0.5)),
                "p95": Self.round(Self.percentile(sortedWork, 0.95)),
                "max": Self.round(sortedWork.last ?? 0),
            ],
            "cpu_percent": [
                "mean": Self.round(mean(samples.map(\.cpu))),
                "max": Self.round(samples.map(\.cpu).max() ?? 0),
            ],
            "memory_mb": [
                "mean": Self.round(mean(samples.map(\.memoryMB))),
                "max": Self.round(samples.map(\.memoryMB).max() ?? 0),
            ],
            "thermal_max": samples.map(\.thermal).max() ?? 0,
            "battery": [
                "start": Double(samples.first?.battery ?? -1),
                "end": Double(samples.last?.battery ?? -1),
            ],
            "player": stats,
            "rust_timing": game.uiTiming(),
        ]
        print("bench: seed \(seed): \(summary["fps"] ?? 0) fps, CPU \(mean(samples.map(\.cpu)))%, "
              + "memory \(samples.map(\.memoryMB).max() ?? 0) MB, "
              + "work \(Self.round(mean(work))) ms (p95 \(Self.round(Self.percentile(sortedWork, 0.95))) ms); "
              + "interval p50 \(Self.round(Self.percentile(sortedIntervals, 0.5))) ms; "
              + "\(summary["rust_timing"] ?? "")")
        return summary
    }

    private func finish() {
        done = true
        game.benchStop()
        var report: [String: Any] = [
            "label": label,
            "date": ISO8601DateFormatter().string(from: started),
            "seconds_per_seed": seconds,
            "max_fps_asked": Double(Self.maximumFrameRate ?? 0),
            "low_power_mode": ProcessInfo.processInfo.isLowPowerModeEnabled,
            "seeds": results,
        ]
        #if canImport(UIKit)
        report["screen_max_fps"] = UIScreen.main.maximumFramesPerSecond
        #endif
        #if os(iOS)
        report["device"] = UIDevice.current.model
        report["system"] = UIDevice.current.systemVersion
        report["battery_state"] = UIDevice.current.batteryState.rawValue
        report["game_mode_key"] =
            Bundle.main.object(forInfoDictionaryKey: "LSSupportsGameMode") as? Bool ?? false
        #endif
        // tvOS gives an app no Documents folder: only Caches.
        #if os(tvOS)
        let place = FileManager.SearchPathDirectory.cachesDirectory
        #else
        let place = FileManager.SearchPathDirectory.documentDirectory
        #endif
        let folder = FileManager.default.urls(for: place, in: .userDomainMask)[0]
        let file = folder.appendingPathComponent("bench-\(label).json")
        do {
            let data = try JSONSerialization.data(
                withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
            try data.write(to: file, options: .atomic)
            print("bench: done, \(file.path)")
        } catch {
            print("bench: no report (\(error))")
        }
    }
}

/// Debug builds, `--perf-log`: each second, the console gets the frames of that second, the
/// work of a frame (mean, p95 and max), the CPU share of the process, and the mean time of
/// each part of a frame in the Rust core (`Game.uiTiming`). For measures of real use, as a
/// player moves the focus with the Siri Remote.
final class PerfLog {
    private let game: Game
    private var frameStart: Double?
    private var secondStart: Double?
    private var frames = 0
    private var work: [Double] = []
    private var cpuStart = 0.0

    private init(game: Game) {
        self.game = game
    }

    static func fromArguments(game: Game) -> PerfLog? {
        #if DEBUG
        guard ProcessInfo.processInfo.arguments.contains("--perf-log") else { return nil }
        return PerfLog(game: game)
        #else
        return nil
        #endif
    }

    func frame(now: Double) {
        frameStart = now
        frames += 1
        guard let start = secondStart else {
            begin(now: now)
            return
        }
        guard now - start >= 1000 else { return }
        let cpu = Self.cpuMs() - cpuStart
        let sorted = work.sorted()
        let mean = sorted.isEmpty ? 0 : sorted.reduce(0, +) / Double(sorted.count)
        let p95 = sorted.isEmpty ? 0 : sorted[min(sorted.count - 1, Int(Double(sorted.count) * 0.95))]
        let seconds = (now - start) / 1000
        print(String(
            format: "perf: %.1f fps, work %.2f ms (p95 %.2f, max %.2f), CPU %.0f%%; %@",
            Double(frames - 1) / seconds, mean, p95, sorted.last ?? 0,
            cpu / (now - start) * 100, game.uiTiming()))
        begin(now: now)
    }

    func frameDone() {
        guard let frameStart else { return }
        work.append(GameSession.now - frameStart)
    }

    private func begin(now: Double) {
        secondStart = now
        frames = 1
        work = []
        cpuStart = Self.cpuMs()
        _ = game.uiTiming()
    }

    private static func cpuMs() -> Double {
        Double(clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID)) / 1_000_000
    }
}

/// Debug builds, `--perf-journal`: a scripted Siri Remote opens the journal, moves the
/// focus to the tabs, holds and moves the thumb, and swipes over the tabs, while the app
/// measures the frames of each step and logs them (`perf-journal:` lines). The steps and
/// their start times in seconds are in `steps`. `--perf-screens`: the same for Options
/// and Help (`perf-screens:` lines), and `--perf-dialogs` for New game, Load game, Save
/// and About (`perf-dialogs:` lines); `--perf-options-dialogs` opens them over Options. `--perf-pictures` writes a picture of each screen
/// that opened, and of each step of the journal, to Caches (`perf-<step>.png`); the times are then not valid. The work of a frame does not count the wait for a free
/// drawable (the display and the GPU are behind); `wait` gives it. `--perf-gpu` also
/// waits for the GPU after each draw and gives its time (`gpu`); `--perf-passes` gives the
/// GPU time of each pass of the slow frames (`perf-passes:` lines). The frame rate can then
/// fall.
final class PerfScript {
    private struct Step {
        let name: String
        let start: Double
        /// A button that goes down at the start of the step for 0.1 s (W3C slot).
        let press: Int?
        /// The thumb on the touch surface at `t` seconds into the step, or nil.
        let thumb: ((Double) -> (Float, Float))?
        /// A command of the app menu at the start of the step.
        var menu: UiMenuCommand? = nil
    }

    /// Swipes of the thumb from top to bottom (`down`) or from bottom to top, one each
    /// half second.
    private static func swipes(down: Bool) -> (Double) -> (Float, Float) {
        { t in
            let phase = t.truncatingRemainder(dividingBy: 0.5)
            guard phase < 0.35 else { return (0, 0) }
            let y = Float(-0.9 + 5 * phase)
            return (0.05, down ? y : -y)
        }
    }

    private static let screenSteps: [Step] = [
        Step(name: "game, no input", start: 0, press: nil, thumb: nil),
        Step(name: "options open", start: 4, press: nil, thumb: nil, menu: .options),
        Step(name: "options, no input", start: 6, press: nil, thumb: nil),
        Step(name: "options, swipes down", start: 9, press: nil, thumb: swipes(down: true)),
        Step(name: "options, swipes up", start: 15, press: nil, thumb: swipes(down: false)),
        Step(name: "options close", start: 21, press: Slot.menu, thumb: nil),
        Step(name: "help open", start: 23, press: nil, thumb: nil, menu: .help),
        Step(name: "help, no input", start: 25, press: nil, thumb: nil),
        Step(name: "help, swipes up", start: 28, press: nil, thumb: swipes(down: false)),
        Step(name: "help, swipes down", start: 34, press: nil, thumb: swipes(down: true)),
        Step(name: "help close", start: 40, press: Slot.menu, thumb: nil),
        Step(name: "pause menu", start: 42, press: Slot.menu, thumb: nil),
        // From the first item the focus goes around to the last one, Options.
        Step(name: "focus to Options", start: 43.5, press: Slot.up, thumb: nil),
        Step(name: "options from pause open", start: 44.5, press: Slot.press, thumb: nil),
        Step(name: "end", start: 46.5, press: nil, thumb: nil),
    ]

    /// The dialogs, opened over the game, or over Options as the Siri Remote opens them.
    private static func dialogSteps(overOptions: Bool) -> [Step] {
        let dialogs: [(String, UiMenuCommand)] = [
            ("new game", .newGame), ("load game", .open), ("save", .save), ("about", .about),
        ]
        var steps = [Step(name: "game, no input", start: 0, press: nil, thumb: nil)]
        if overOptions {
            steps.append(Step(name: "options", start: 5, press: nil, thumb: nil, menu: .options))
        }
        for (index, (name, menu)) in dialogs.enumerated() {
            let start = 7 + 8 * Double(index)
            steps += [
                Step(name: "\(name) open", start: start, press: nil, thumb: nil, menu: menu),
                Step(name: "\(name), swipes down", start: start + 2, press: nil,
                     thumb: swipes(down: true)),
                Step(name: "\(name), swipes up", start: start + 4, press: nil,
                     thumb: swipes(down: false)),
                Step(name: "\(name) close", start: start + 6, press: Slot.menu, thumb: nil),
            ]
        }
        return steps + [Step(name: "end", start: 39, press: nil, thumb: nil)]
    }

    private static let id = "Siri Remote (1st generation)"
    /// The W3C slots of the remote buttons.
    private enum Slot {
        static let press = 0
        static let menu = 9
        static let up = 12
        static let down = 13
    }
    private static let journalSteps: [Step] = [
        Step(name: "game, no input", start: 0, press: nil, thumb: nil),
        Step(name: "pause menu", start: 5, press: Slot.menu, thumb: nil),
        Step(name: "focus to Journal", start: 7, press: Slot.down, thumb: nil),
        Step(name: "focus to Journal 2", start: 7.5, press: Slot.down, thumb: nil),
        Step(name: "journal opens", start: 8, press: Slot.press, thumb: nil),
        Step(name: "journal, no input", start: 9.5, press: nil, thumb: nil),
        Step(name: "focus to the tabs", start: 13, press: nil, thumb: { t in
            let phase = t.truncatingRemainder(dividingBy: 0.5)
            return phase < 0.35 ? (Float(0.9 - 5 * phase), 0.05) : (0, 0)
        }),
        Step(name: "tabs, no input", start: 17, press: nil, thumb: nil),
        Step(name: "thumb held, small moves", start: 20, press: nil, thumb: { t in
            (0.1 + 0.15 * Float(cos(t * 3)), 0.1 + 0.15 * Float(sin(t * 3)))
        }),
        Step(name: "swipes over the tabs", start: 26, press: nil, thumb: { t in
            let phase = t.truncatingRemainder(dividingBy: 2) / 2
            return (0.05, Float(phase < 0.5 ? -0.8 + 3.2 * phase : 2.4 - 3.2 * phase))
        }),
        Step(name: "thumb off", start: 34, press: nil, thumb: nil),
        Step(name: "end", start: 38, press: nil, thumb: nil),
    ]
    private let game: Game
    private let steps: [Step]
    /// The first word of the log lines.
    private let label: String
    private var begin: Double?
    private var index = 0
    private var frameStart: Double?
    private var workStart: Double?
    private var intervals: [Double] = []
    private var work: [Double] = []
    private var waits: [Double] = []
    private var gpu: [Double] = []

    private init(game: Game, steps: [Step], label: String) {
        self.game = game
        self.steps = steps
        self.label = label
    }

    /// The frame graph of debug builds draws each 100 ms: off while the script runs, as in
    /// a release build. The value before the script, to put back at the end.
    private var graphWas: Bool?

    private func setUp() {
        let arguments = ProcessInfo.processInfo.arguments
        let passes = arguments.contains("--perf-passes")
        if passes || arguments.contains("--perf-gpu") {
            game.uiMeasureGpu(on: true, passes: passes)
        }
        graphWas = game.toggles().first { $0.name == "frame-stats" }?.on
        try? game.setToggle(name: "frame-stats", on: false)
    }

    private func tearDown() {
        game.uiMeasureGpu(on: false, passes: false)
        if let graphWas {
            try? game.setToggle(name: "frame-stats", on: graphWas)
        }
    }

    static func fromArguments(game: Game) -> PerfScript? {
        #if DEBUG
        let arguments = ProcessInfo.processInfo.arguments
        if arguments.contains("--perf-journal") {
            return PerfScript(game: game, steps: journalSteps, label: "perf-journal")
        }
        if arguments.contains("--perf-screens") {
            return PerfScript(game: game, steps: screenSteps, label: "perf-screens")
        }
        if arguments.contains("--perf-dialogs") {
            return PerfScript(
                game: game, steps: dialogSteps(overOptions: false), label: "perf-dialogs")
        }
        if arguments.contains("--perf-options-dialogs") {
            return PerfScript(
                game: game, steps: dialogSteps(overOptions: true), label: "perf-dialogs")
        }
        return nil
        #else
        return nil
        #endif
    }

    /// The start of a frame: the remote of this moment. True while the script runs: the
    /// real gamepads must then stay quiet, as their idle state would lift the thumb.
    func frame(now: Double) -> Bool {
        if self.begin == nil {
            setUp()
        }
        let begin = self.begin ?? now
        self.begin = begin
        let seconds = (now - begin) / 1000
        if let frameStart {
            intervals.append(now - frameStart)
            // A dropped frame: more than one and a half display frames since the last one.
            if now - frameStart > 30, index < steps.count - 1 {
                let parts = game.uiLastFrame().map { String(format: "%.1f", $0) }
                print(String(
                    format: "perf-late: %@ +%.2f s: interval %.1f ms; last ui fog upload draw present warm wait gpu %@",
                    steps[index].name, seconds - steps[index].start, now - frameStart,
                    parts.joined(separator: " ")))
            }
        }
        frameStart = now
        workStart = now
        while index + 1 < steps.count, seconds >= steps[index + 1].start {
            report()
            #if DEBUG
            if ProcessInfo.processInfo.arguments.contains("--perf-pictures"),
               label == "perf-journal" || steps[index].name.hasSuffix("open") {
                let name = steps[index].name.replacingOccurrences(of: ",", with: "")
                    .replacingOccurrences(of: " ", with: "-")
                GameSession.writeSnapshot(of: game, to: "perf-\(name).png")
            }
            #endif
            // The report is not work of the frame.
            workStart = GameSession.now
            index += 1
            if index == steps.count - 1 {
                print("\(label): done")
                tearDown()
            } else if let menu = steps[index].menu {
                game.uiMenu(command: menu, timeMs: now)
            }
        }
        guard index < steps.count - 1 else { return false }
        let step = steps[index]
        let into = seconds - step.start
        var buttons = [Float](repeating: 0, count: 17)
        if let press = step.press, into < 0.1 {
            buttons[press] = 1
        }
        let thumb = step.thumb?(into) ?? (0, 0)
        game.uiGamepad(
            index: 0, id: Self.id, buttons: buttons, axes: [thumb.0, thumb.1, 0, 0],
            timeMs: now)
        return true
    }

    func frameDone() {
        guard let frameStart, let workStart, let begin, index < steps.count - 1 else { return }
        let last = game.uiLastFrame()
        let wait = last.count > 6 ? last[6] : 0
        let ms = GameSession.now - workStart - wait
        work.append(ms)
        waits.append(wait)
        if last.count > 7, last[7] > 0 {
            gpu.append(last[7])
        }
        // The goal: no frame with more than 8 ms of work.
        if ms > 8 {
            let parts = last.map { String(format: "%.1f", $0) }
            print(String(
                format: "perf-slow: %@ +%.2f s: work %.1f ms; ui fog upload draw present warm wait gpu %@",
                steps[index].name, (frameStart - begin) / 1000 - steps[index].start, ms,
                parts.joined(separator: " ")))
        }
        let passes = game.uiLastPasses()
        if ms > 8, !passes.isEmpty {
            print("perf-passes: \(steps[index].name): \(passes)")
        }
    }

    private func report() {
        let name = steps[index].name
        let sortedIntervals = intervals.sorted()
        let sortedWork = work.sorted()
        let sortedWaits = waits.sorted()
        let sortedGpu = gpu.sorted()
        func at(_ values: [Double], _ part: Double) -> Double {
            values.isEmpty ? 0 : values[min(values.count - 1, Int(Double(values.count) * part))]
        }
        let seconds = steps[index + 1].start - steps[index].start
        print(String(
            format: "%@: %@: %.1f fps; interval p50 %.1f p95 %.1f max %.1f ms; "
                + "work mean %.2f p95 %.2f max %.2f ms; wait p95 %.1f max %.1f; "
                + "gpu p50 %.1f p95 %.1f max %.1f (%d); %@",
            label, name, Double(intervals.count) / seconds, at(sortedIntervals, 0.5),
            at(sortedIntervals, 0.95), sortedIntervals.last ?? 0,
            sortedWork.isEmpty ? 0 : sortedWork.reduce(0, +) / Double(sortedWork.count),
            at(sortedWork, 0.95), sortedWork.last ?? 0, at(sortedWaits, 0.95),
            sortedWaits.last ?? 0, at(sortedGpu, 0.5), at(sortedGpu, 0.95), sortedGpu.last ?? 0,
            sortedGpu.count, game.uiTiming()))
        intervals = []
        work = []
        waits = []
        gpu = []
    }
}
