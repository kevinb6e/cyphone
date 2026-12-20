/// Plays the US default ringback — 440 Hz + 480 Hz, 2 s on / 4 s off — while
/// an outgoing call is ringing at the far end (the snapshot's 180 Ringing
/// marker; outgoing-call-ringback). Same shape as `DTMFPlayer`: one
/// singleton AVAudioEngine, one player node; a fresh 6 s cycle buffer is
/// rendered per repetition and re-scheduled by a timer while the flag holds.
import AVFoundation

final class RingbackPlayer: @unchecked Sendable {
    static let shared = RingbackPlayer()

    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    private let format: AVAudioFormat
    private let sampleRate = 44100.0
    /// Tone length and silence length of one cycle, in seconds.
    private let onSeconds = 2.0
    private let cycleSeconds = 6.0
    private var timer: Timer?

    private init() {
        format = AVAudioFormat(standardFormatWithSampleRate: sampleRate, channels: 1)!
        engine.attach(player)
        engine.connect(player, to: engine.mainMixerNode, format: format)
        try? engine.start()
    }

    /// One full ringback cycle: 2 s of the 440+480 pair, then 4 s of
    /// silence. Same gain (0.22 per sine) and 6 ms edge fade as the keypad
    /// sines, so the cycle neither clicks nor clips against them.
    private func renderCycle() -> AVAudioPCMBuffer {
        let onFrames = AVAudioFrameCount(sampleRate * onSeconds)
        let total = AVAudioFrameCount(sampleRate * cycleSeconds)
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: total) else {
            fatalError("cannot allocate ringback cycle buffer")
        }
        buffer.frameLength = total
        let samples = buffer.floatChannelData![0]
        let fade = 0.006 * sampleRate
        for i in 0..<Int(onFrames) {
            let t = Double(i) / sampleRate
            var v = Float(0.22 * sin(2 * .pi * 440 * t) + 0.22 * sin(2 * .pi * 480 * t))
            if Double(i) < fade {
                v *= Float(Double(i) / fade)
            } else if Double(i) > Double(onFrames) - fade {
                v *= Float((Double(onFrames) - Double(i)) / fade)
            }
            samples[i] = v
        }
        // The remaining 4 s stay zero: silence.
        return buffer
    }

    /// Start or stop the ringback. Idempotent on purpose: the shell writes
    /// the call state here on every poll tick. Must be called on the main
    /// thread (the timer needs the main run loop).
    func setRinging(_ on: Bool) {
        if on, timer == nil {
            player.scheduleBuffer(renderCycle())
            if !player.isPlaying { player.play() }
            timer = Timer.scheduledTimer(withTimeInterval: cycleSeconds, repeats: true) { [weak self] _ in
                guard let self else { return }
                self.player.scheduleBuffer(self.renderCycle())
            }
        } else if !on, let timer {
            self.timer = nil
            timer.invalidate()
            player.stop()
        }
    }
}
