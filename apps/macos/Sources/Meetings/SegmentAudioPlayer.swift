import AVFoundation
import Observation

/// Проигрывание фрагмента реплики.
///
/// Отдельный объект, а не метод presentation model: держит
/// `AVAudioEngine`, который обязан пережить перерисовку списка. Внутри
/// модели движок дёргался бы на каждое обновление строки.
@Observable
@MainActor
final class SegmentAudioPlayer {
    private(set) var isPlaying = false

    private let engine = AVAudioEngine()
    private let node = AVAudioPlayerNode()
    private var playbackID = UUID()
    private var isAttached = false

    /// `nil`, когда играть нечего: `sampleRate == 0` — это ответ ядра
    /// «записи за диапазон нет», а не сбой.
    static func buffer(from fragment: FfiAudioFragment) -> AVAudioPCMBuffer? {
        guard fragment.sampleRate > 0 else { return nil }
        let frames = fragment.pcm.count / 2
        guard frames > 0,
              let format = AVAudioFormat(
                  commonFormat: .pcmFormatFloat32,
                  sampleRate: Double(fragment.sampleRate),
                  channels: 1,
                  interleaved: false
              ),
              let buffer = AVAudioPCMBuffer(
                  pcmFormat: format,
                  frameCapacity: AVAudioFrameCount(frames)
              )
        else { return nil }

        buffer.frameLength = AVAudioFrameCount(frames)
        guard let target = buffer.floatChannelData?[0] else { return nil }
        fragment.pcm.withUnsafeBytes { raw in
            for index in 0 ..< frames {
                let low = UInt16(raw[index * 2])
                let high = UInt16(raw[index * 2 + 1])
                let sample = Int16(bitPattern: low | (high << 8))
                target[index] = Float(sample) / Float(Int16.max)
            }
        }
        return buffer
    }

    @discardableResult
    func play(fragment: FfiAudioFragment) -> Bool {
        guard let buffer = Self.buffer(from: fragment) else { return false }
        stop()
        if !isAttached {
            engine.attach(node)
            isAttached = true
        }
        engine.connect(node, to: engine.mainMixerNode, format: buffer.format)
        do {
            try engine.start()
        } catch {
            return false
        }
        let current = playbackID
        isPlaying = true
        node.scheduleBuffer(buffer, completionCallbackType: .dataPlayedBack) { [weak self] _ in
            Task { @MainActor in
                guard self?.playbackID == current else { return }
                self?.stop()
            }
        }
        node.play()
        return true
    }

    func stop() {
        playbackID = UUID()
        if node.isPlaying {
            node.stop()
        }
        if engine.isRunning {
            engine.stop()
        }
        isPlaying = false
    }
}
