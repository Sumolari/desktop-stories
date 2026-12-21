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
