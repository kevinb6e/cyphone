/// Plays classic dual-tone DTMF feedback on keypad and in-call pad presses.
/// Singleton AVAudioEngine — one engine, one player, buffers queued per press.
import AVFoundation

final class DTMFPlayer: @unchecked Sendable {
    static let shared = DTMFPlayer()

    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    private let format: AVAudioFormat

    // Row × column frequency table (ITU-T Q.23).
    private static let frequencies: [Character: (low: Double, high: Double)] = [
        "1": (697, 1209), "2": (697, 1336), "3": (697, 1477),
        "4": (770, 1209), "5": (770, 1336), "6": (770, 1477),
        "7": (852, 1209), "8": (852, 1336), "9": (852, 1477),
        "*": (941, 1209), "0": (941, 1336), "#": (941, 1477),
    ]

    private init() {
        format = AVAudioFormat(standardFormatWithSampleRate: 44100, channels: 1)!
        engine.attach(player)
        engine.connect(player, to: engine.mainMixerNode, format: format)
        try? engine.start()
    }

    /// Play DTMF tone for `key` (single character string).
    func play(_ key: String, duration: Double = 0.12) {
        guard let ch = key.first,
              let (low, high) = Self.frequencies[ch] else { return }

        let sampleRate = 44100.0
        let frameCount = AVAudioFrameCount(sampleRate * duration)
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frameCount) else { return }
        buffer.frameLength = frameCount

        let samples = buffer.floatChannelData![0]
        for i in 0..<Int(frameCount) {
            let t = Double(i) / sampleRate
            // 0.3 amplitude each so sum stays well below 1.0
            samples[i] = Float(0.3 * sin(2 * .pi * low * t)
                             + 0.3 * sin(2 * .pi * high * t))
        }

        player.scheduleBuffer(buffer)
        if !player.isPlaying { player.play() }
    }
}
