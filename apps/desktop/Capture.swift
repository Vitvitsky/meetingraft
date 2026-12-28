import AppKit
import Darwin
import Foundation

private struct Line: Encodable {
    let channel: String
    let text: String
    let partial: Bool
}

private struct Update: Encodable {
    var status = "starting"
    var id = ""
    var seconds = 0
    var mic = 0.0
    var system = 0.0
    var lines: [Line] = []
    var error = ""

    mutating func append(_ events: [FfiCaptionEvent]) {
        for event in events where !event.text.isEmpty {
            lines.append(Line(channel: event.channel, text: event.text, partial: event.phase == .partial))
        }
    }

    mutating func emit() -> Bool {
        defer { lines.removeAll(keepingCapacity: true) }
        do {
            var data = try JSONEncoder().encode(self)
            data.append(10)
            try FileHandle.standardOutput.write(contentsOf: data)
            return true
        } catch { return false }
    }

    mutating func cancel() {
        status = "idle"
        _ = emit()
    }

    mutating func fail(_ message: String) {
        status = "error"
        error = message
        _ = emit()
    }
}

@main
struct Capture {
    /// Rust закрывает канал по команде остановки. При аварии окна EOF также
    /// позволяет сохранить хвост в ядре, даже если получателя отчёта уже нет.
    static func stopped() -> Bool {
        var byte: UInt8 = 0
        let result = read(STDIN_FILENO, &byte, 1)
        return result >= 0 || (errno != EAGAIN && errno != EINTR)
    }

    @MainActor
    static func main() async {
        signal(SIGPIPE, SIG_IGN)
        var update = Update()
        guard fcntl(STDIN_FILENO, F_SETFL, O_NONBLOCK) == 0,
              CommandLine.arguments.count == 2 else { return }
        guard !stopped() else { return update.cancel() }
        let root = URL(fileURLWithPath: CommandLine.arguments[1])
        #if !CONTROL
            guard NSRunningApplication.runningApplications(withBundleIdentifier: "com.vitvitsky.meetingraft").isEmpty else {
                return update.fail("Закройте MeetingRaft для macOS, чтобы записью управлял только Desktop.")
            }
        #endif
        let lock = open(root.appendingPathComponent(".desktop-recording.lock").path, O_CREAT | O_RDWR, 0o600)
        guard lock >= 0, flock(lock, LOCK_EX | LOCK_NB) == 0 else {
            return update.fail("Каталог записи недоступен или занят другой записью Desktop.")
        }
        defer { close(lock) }
        let core = MeetingCore.withDataRoot(dataRoot: root.path)
        if let models = core.desktopModels() {
            guard models.error.isEmpty else { return update.fail(models.error) }
            core.setPreferredWhisperModel(modelId: models.liveModel)
        }
        #if CONTROL
            let control = Control(root: root)
            let capture = control.coordinator(core)
        #else
            let capture = AudioCaptureCoordinator(core: core)
        #endif
        let modelError = "Whisper недоступен. Проверьте модель живых субтитров в разделе «Модели»."
        guard !capture.whisperModelPath.isEmpty else { return update.fail(modelError) }
        let micError = "Нет доступа к микрофону. Проверьте вход и разрешение в настройках конфиденциальности macOS."
        let systemError = "Системный звук недоступен. Проверьте разрешение на запись системного аудио в настройках конфиденциальности macOS."
        guard !stopped() else { return update.cancel() }
        #if !CONTROL
            let granted = await AudioPermissions.requestMicrophone()
            guard !stopped() else { return update.cancel() }
            guard granted else { return update.fail(micError) }
        #endif
        capture.warmUpSystemAudio()
        guard !stopped() else { return update.cancel() }
        guard capture.systemAudioAvailable else { return update.fail(systemError) }
        await capture.startRecording()
        guard capture.isRecording, let id = capture.sessionId else {
            if capture.lastErrorIsMicrophone {
                return update.fail(micError)
            }
            return update.fail(capture.lastError?.contains("Whisper") == true ? modelError : "Не удалось открыть сессию. Проверьте хранилище и модель.")
        }
        update.id = id
        #if !CONTROL
            let start = ContinuousClock.now
        #endif
        var issue: String?
        if !capture.systemAudioAvailable {
            issue = systemError
        } else if capture.sttBackend != "whisper" {
            issue = modelError
        }
        while issue == nil, !stopped() {
            #if CONTROL
                if !control.send() { break }
            #endif
            try? await Task.sleep(for: .milliseconds(100))
            #if CONTROL
                update.seconds = control.audioSeconds
            #else
                update.seconds = Int(start.duration(to: .now).components.seconds)
            #endif
            if capture.lastError != nil {
                issue = "Сбой сохранения аудио. Проверьте свободное место и доступ к библиотеке."
                break
            }
            if capture.missingBuffers(.mic) || capture.missingBuffers(.system) {
                let name = capture.missingBuffers(.mic) ? "микрофон" : "системный звук"
                issue = "Потерян канал «\(name)». Запись остановлена. Проверьте доступ и устройство."
                break
            }
            if capture.micStartOffsetMs != nil, capture.systemStartOffsetMs != nil {
                update.status = "recording"
            }
            update.mic = capture.inputLevel
            update.system = capture.systemLevel
            update.append(core.drainLiveCaptions())
            if !update.emit() { break }
        }
        capture.stopRecording()
        // Последнее окно Whisper обрабатывается при закрытии сессии.
        update.append(core.drainLiveCaptions())
        if capture.lastError != nil { issue = "Не удалось полностью сохранить запись. Проверьте библиотеку и свободное место." }
        if let issue { return update.fail(issue) }
        for (name, offset) in [("mic", capture.micStartOffsetMs), ("system", capture.systemStartOffsetMs)] {
            let from = offset ?? 0
            let part = core.segmentAudio(meetingId: id, channelCode: name, startMs: from, endMs: from + 5000)
            guard !part.pcm.isEmpty else {
                return update.fail("После остановки не удалось прочитать обе дорожки. Проверьте встречу в библиотеке.")
            }
        }
        #if CONTROL
            if !control.verify(core, id: id) { return update.fail("Перепутаны дорожки или отсутствует контрольная речь.") }
        #endif
        update.status = "finished"
        _ = update.emit()
    }
}
