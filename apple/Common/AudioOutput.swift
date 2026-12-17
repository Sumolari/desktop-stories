import AVFoundation

/// Plays the sounds and the music of the game: the audio system asks for samples, and the
/// game mixes them (mono, at the rate of the game).
final class AudioOutput {
    private let engine = AVAudioEngine()
    #if DEBUG
    /// Debug: the render calls and the loudest sample since the last `takeProbe`.
    private var probe = (calls: 0, peak: Float(0))

    func takeProbe() -> (calls: Int, peak: Float) {
        defer { probe = (0, 0) }
        return probe
    }
    #endif

    init?(game: Game) {
        #if os(iOS) || os(tvOS)
        // The game sounds mix with the other audio of the device, and the silent switch
        // mutes them.
        try? AVAudioSession.sharedInstance().setCategory(.ambient)
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        guard let format = AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: Double(game.audioRate()),
            channels: 1,
            interleaved: false)
        else {
            return nil
        }
        weak var output: AudioOutput?
        let source = AVAudioSourceNode(format: format) { _, _, frameCount, audioBufferList in
            let samples = game.mixAudio(count: frameCount)
            #if DEBUG
            output?.probe.calls += 1
            output?.probe.peak = max(output?.probe.peak ?? 0, samples.map(abs).max() ?? 0)
            #endif
            let buffers = UnsafeMutableAudioBufferListPointer(audioBufferList)
            for buffer in buffers {
                guard let data = buffer.mData?.assumingMemoryBound(to: Float.self) else {
                    continue
                }
                for index in 0..<Int(frameCount) {
                    data[index] = index < samples.count ? samples[index] : 0
                }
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

    func stop() {
        engine.stop()
    }

    /// Silences all the output (the sound button of the UI), or gives it back.
    var muted: Bool {
        get { engine.mainMixerNode.outputVolume == 0 }
        set { engine.mainMixerNode.outputVolume = newValue ? 0 : 1 }
    }
}
