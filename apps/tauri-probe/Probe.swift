import Darwin
import Foundation

/// Контрольный вход использует тот же координатор и часы, что и устройства.
final class FixtureTap: AudioTapping {
    private var handler: SamplesHandler?

    func start(onSamples: @escaping SamplesHandler) {
        handler = onSamples
    }

    func send(_ samples: [Float]) {
        handler?(samples, mach_absolute_time())
    }

    func stop() {
        handler = nil
    }
}

struct Report: Encodable {
    var status = "starting"
    var mic = 0.0
    var system = 0.0
    var micMs: UInt64 = 0
    var systemMs: UInt64 = 0
    var micPeak = 0
    var systemPeak = 0
    var events = 0
    var caption = ""
    var lost = false

    func emit() throws {
        var data = try JSONEncoder().encode(self)
        data.append(10)
        try FileHandle.standardOutput.write(contentsOf: data)
    }
}

@main
struct Probe {
    static func peak(_ fragment: FfiAudioFragment) -> Int {
        fragment.pcm.withUnsafeBytes { bytes in
            stride(from: 0, to: bytes.count - 1, by: 2).reduce(0) {
                max($0, abs(Int(bytes.loadUnaligned(fromByteOffset: $1, as: Int16.self))))
            }
        }
    }

    @MainActor
    static func main() async throws {
        let args = CommandLine.arguments
        guard args.count == 3, ["fixture", "silent", "devices"].contains(args[1]) else { exit(2) }
        let devices = args[1] == "devices"
        let root = URL(fileURLWithPath: args[2])
        let core = MeetingCore.withDataRoot(dataRoot: root.path)
        let mic = FixtureTap()
        let system = FixtureTap()
        let capture = devices ? AudioCaptureCoordinator(core: core) :
            AudioCaptureCoordinator(core: core, microphone: mic, systemAudio: system,
                                    requestMicrophonePermission: { true }, readMicrophonePermission: { .granted })
        var report = Report()
        guard !capture.whisperModelPath.isEmpty else {
            report.status = "model"
            return try report.emit()
        }
        let speech = try Data(contentsOf: root.appendingPathComponent("speech.raw")).withUnsafeBytes {
            Array($0.bindMemory(to: Float.self))
        }
        await capture.startRecording()
        guard capture.isRecording, let id = capture.sessionId else {
            report.status = capture.lastErrorIsMicrophone ? "microphone" : "start"
            return try report.emit()
        }
        guard capture.sttBackend == "whisper", capture.systemAudioAvailable else {
            capture.stopRecording()
            report.status = "system"
            return try report.emit()
        }
        report.status = "recording"
        try report.emit()
        let playback = Process()
        if devices {
            playback.executableURL = URL(fileURLWithPath: "/usr/bin/afplay")
            playback.arguments = [root.appendingPathComponent("speech.aiff").path]
            try playback.run()
        }
        let silence = [Float](repeating: 0, count: 1600)
        let started = ContinuousClock.now
        for tick in 0 ..< 120 {
            if !devices {
                let start = (tick % 60) * 1600
                let block = Array(speech.dropFirst(start).prefix(1600))
                let samples = block + silence.dropFirst(block.count)
                mic.send(tick < 60 ? samples : silence)
                system.send(tick >= 60 && args[1] != "silent" ? samples : silence)
            }
            try await Task.sleep(until: started + .milliseconds((tick + 1) * 100), clock: .continuous)
            report.mic = capture.inputLevel
            report.system = capture.systemLevel
            report.lost = report.lost || capture.missingBuffers(.mic) || capture.missingBuffers(.system)
            for event in capture.drainLiveCaptions() where !event.text.isEmpty {
                report.events += 1
                report.caption = event.text
            }
            try report.emit()
        }
        if playback.isRunning { playback.terminate() }
        capture.stopRecording()
        let a = core.segmentAudio(meetingId: id, channelCode: "mic", startMs: 0, endMs: 20000)
        let b = core.segmentAudio(meetingId: id, channelCode: "system", startMs: 0, endMs: 20000)
        report.micMs = UInt64(a.durationMs)
        report.systemMs = UInt64(b.durationMs)
        report.micPeak = peak(a)
        report.systemPeak = peak(b)
        // В контроле речь поступает по очереди. Копирование одного входа
        // в оба файла и перестановка каналов должны провалить проверку.
        if !devices {
            let earlySystem = core.segmentAudio(meetingId: id, channelCode: "system", startMs: 0, endMs: 5500)
            let lateMic = core.segmentAudio(meetingId: id, channelCode: "mic", startMs: 6500, endMs: 11000)
            if earlySystem.pcm.isEmpty || lateMic.pcm.isEmpty || peak(earlySystem) > 32 || peak(lateMic) > 32 {
                report.status = "routing"
                return try report.emit()
            }
        }
        report.status = capture.lastError == nil ? "finished" : "capture"
        try report.emit()
    }
}
