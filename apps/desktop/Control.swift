import Darwin
import Foundation

private final class Tap: AudioTapping {
    var handler: SamplesHandler?
    func start(onSamples: @escaping SamplesHandler) { handler = onSamples }
    func stop() { handler = nil }
}

/// Собирается только для проверки. Устройства и пользовательская база не открываются.
final class Control {
    private let mic = Tap()
    private let system = Tap()
    private var tick = 0
    // Смена дорожек определяется количеством отправленных 100-мс блоков.
    // При занятом GPU настенные часы могут обогнать контрольный сигнал.
    var audioSeconds: Int {
        tick / 10
    }
    private let speech: [Float]
    private let missing: Bool

    init(root: URL) {
        speech = (try? Data(contentsOf: root.appendingPathComponent("speech.raw")))?.withUnsafeBytes {
            Array($0.bindMemory(to: Float.self))
        } ?? []
        missing = FileManager.default.fileExists(atPath: root.appendingPathComponent("missing").path)
    }

    @MainActor
    func coordinator(_ core: MeetingCore) -> AudioCaptureCoordinator {
        AudioCaptureCoordinator(core: core, microphone: mic, systemAudio: system, requestMicrophonePermission: { true }, readMicrophonePermission: { .granted })
    }

    func verify(_ core: MeetingCore, id: String) -> Bool {
        func hasSignal(_ name: String, _ from: UInt64, _ to: UInt64) -> Bool? {
            let part = core.segmentAudio(meetingId: id, channelCode: name, startMs: from, endMs: to)
            guard !part.pcm.isEmpty else { return nil }
            return part.pcm.withUnsafeBytes { bytes in
                stride(from: 0, to: bytes.count - 1, by: 2).contains {
                    abs(Int(bytes.loadUnaligned(fromByteOffset: $0, as: Int16.self))) > 32
                }
            }
        }
        return hasSignal("mic", 0, 5500) == true && hasSignal("system", 0, 5500) == false &&
            hasSignal("mic", 6500, 10500) == false && hasSignal("system", 6500, 10500) == true
    }

    func send() -> Bool {
        guard tick < 120 else { return false }
        let silence = [Float](repeating: 0, count: 1600)
        let block = Array(speech.dropFirst((tick % 60) * 1600).prefix(1600))
        let samples = block + silence.dropFirst(block.count)
        let now = mach_absolute_time()
        mic.handler?(tick < 60 ? samples : silence, now)
        if !missing { system.handler?(tick >= 60 ? samples : silence, now) }
        tick += 1
        return true
    }
}
