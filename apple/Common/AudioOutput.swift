import AVFoundation

/// Plays the sounds and the music of the game: the audio system asks for samples, and the
/// game mixes them (mono, at the rate of the game).
///
/// The audio session and the engine take tens of milliseconds to start (80–120 ms on the
/// Apple TV HD). So the app starts an output at launch on a queue (`prepare`), after the
/// SoundFont, while it makes the game and the view, and the session takes it (`take`)
/// before the first frame: the sound plays from the first frame. Until `play`, the output
/// plays silence.
final class AudioOutput {
    private let engine = AVAudioEngine()
    private let feed = Feed()
    #if DEBUG
    /// Debug: the render calls and the loudest sample since the last `takeProbe`.
    private var probe = (calls: 0, peak: Float(0))

    func takeProbe() -> (calls: Int, peak: Float) {
        defer { probe = (0, 0) }
        return probe
    }
    #endif

    private init?() {
        #if os(iOS) || os(tvOS)
        // The game sounds mix with the other audio of the device, and the silent switch
        // mutes them.
        try? AVAudioSession.sharedInstance().setCategory(.ambient)
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        guard let format = AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: Double(audioRate()),
            channels: 1,
            interleaved: false)
        else {
            return nil
        }
        weak var output: AudioOutput?
        let feed = self.feed
        let source = AVAudioSourceNode(format: format) { _, _, frameCount, audioBufferList in
            // Little-endian Float32 values, as the samples of the format on Apple CPUs.
            let samples = feed.mix(count: frameCount)
            let size = Int(frameCount) * MemoryLayout<Float>.size
            let filled = min(samples.count, size)
            #if DEBUG
            output?.probe.calls += 1
            samples.withUnsafeBytes { raw in
                for offset in stride(from: 0, to: filled, by: MemoryLayout<Float>.size) {
                    let sample = abs(raw.loadUnaligned(fromByteOffset: offset, as: Float.self))
                    output?.probe.peak = max(output?.probe.peak ?? 0, sample)
                }
            }
            #endif
            let buffers = UnsafeMutableAudioBufferListPointer(audioBufferList)
            for buffer in buffers {
                guard let data = buffer.mData else {
                    continue
                }
                samples.withUnsafeBytes { raw in
                    if let source = raw.baseAddress {
                        data.copyMemory(from: source, byteCount: filled)
                    }
                }
                (data + filled).initializeMemory(as: UInt8.self, repeating: 0, count: size - filled)
            }
            return noErr
        }
        engine.attach(source)
        engine.connect(source, to: engine.mainMixerNode, format: format)
        output = self
        do {
            try engine.start()
        } catch {
            print("audio: the engine does not start: \(error)")
            return nil
        }
    }

    /// Starts an output on a queue, once; `take` gives it. Call it at launch, on the main
    /// thread.
    static func prepare() {
        guard !prepareStarted else { return }
        prepareStarted = true
        ready.enter()
        queue.async {
            // The first world needs the SoundFont before the first frame needs the output.
            waitForSoundFont()
            prepared = AudioOutput()
            ready.leave()
        }
    }

    /// The output that `prepare` started (it waits for the end of the start), or a new one
    /// when the app took it already. Call it on the main thread.
    static func take() -> AudioOutput? {
        prepare()
        ready.wait()
        if let output = prepared {
            prepared = nil
            return output
        }
        return AudioOutput()
    }

    private static let queue = DispatchQueue(label: "audio output", qos: .userInitiated)
    private static let ready = DispatchGroup()
    private static var prepareStarted = false
    /// Written on `queue` before `ready` leaves, read on the main thread after it.
    private static var prepared: AudioOutput?

    /// Plays the sounds and the music of `game` from now on.
    func play(_ game: Game) {
        feed.set(game)
    }

    func stop() {
        engine.stop()
        feed.set(nil)
    }

    /// Silences all the output (the sound button of the UI), or gives it back.
    var muted: Bool {
        get { engine.mainMixerNode.outputVolume == 0 }
        set { engine.mainMixerNode.outputVolume = newValue ? 0 : 1 }
    }

    /// The game that the audio thread mixes, set on the main thread.
    private final class Feed {
        private let lock = NSLock()
        private var game: Game?

        func set(_ game: Game?) {
            lock.lock()
            self.game = game
            lock.unlock()
        }

        /// The bytes of the next samples of the game, or none (silence) before `set`.
        func mix(count: UInt32) -> Data {
            lock.lock()
            let game = self.game
            lock.unlock()
            return game?.mixAudio(count: count) ?? Data()
        }
    }
}
