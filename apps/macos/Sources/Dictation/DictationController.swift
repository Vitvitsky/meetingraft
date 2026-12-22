import AppKit
import ApplicationServices
import Foundation
import Observation

/// Диктовка: микрофон → ядро → вставка в активное приложение или заметка.
///
/// Это отдельный путь от записи встречи: в историю встреч не пишется,
/// системный звук не поднимает. Голос вставляется через pasteboard и
/// синтетический ⌘V — без Accessibility остаётся только скопировать
/// текст в буфер и честно сказать об этом.
@Observable
@MainActor
final class DictationController {
    enum Mode: Equatable {
        /// Вставить текст в активное приложение.
        case paste
        /// Сохранить текст новой заметкой.
        case note
    }

    enum Phase: Equatable {
        case idle
        case starting
        case recording
        case processing
    }

    private(set) var phase: Phase = .idle
    private(set) var activeMode: Mode = .paste
    private(set) var partialText = ""
    private(set) var lastError: String?
    /// id только что созданной голосовой заметки — NotesView реагирует.
    private(set) var lastNoteID: String?
    private(set) var lastPastedText = ""
    var backend: String = "idle"
    var hotKeysRegistered = false

    private let core: MeetingCore
    private let microphone = MicrophoneCapture()
    private var chunker = AudioChunkPipeline()
    private var permissionRequest: @Sendable () async -> Bool

    init(
        core: MeetingCore,
        permissionRequest: @escaping @Sendable () async -> Bool = {
            await AudioPermissions.requestMicrophone()
        }
    ) {
        self.core = core
        self.permissionRequest = permissionRequest
    }

    var isRecording: Bool {
        phase == .recording
    }

    var isBusy: Bool {
        phase != .idle
    }

    /// Зарегистрировать глобальные сочетания. Повторный вызов безопасен.
    func registerHotKeys() {
        guard !hotKeysRegistered else { return }
        let pasteOK = GlobalHotKeyCenter.shared.register(
            keyCode: DictationHotKey.pasteKeyCode,
            modifiers: DictationHotKey.modifiers
        ) { [weak self] in
            self?.toggle(mode: .paste)
        }
        let noteOK = GlobalHotKeyCenter.shared.register(
            keyCode: DictationHotKey.noteKeyCode,
            modifiers: DictationHotKey.modifiers
        ) { [weak self] in
            self?.toggle(mode: .note)
        }
        hotKeysRegistered = pasteOK && noteOK
        if !hotKeysRegistered {
            lastError = String(localized: "Could not register dictation shortcuts")
        }
    }

    /// Начать/остановить диктовку в выбранном режиме.
    func toggle(mode: Mode) {
        switch phase {
        case .idle:
            start(mode: mode)
        case .recording:
            if activeMode == mode {
                stop()
            }
        case .starting, .processing:
            break
        }
    }

    func cancel() {
        guard phase == .recording || phase == .starting else { return }
        microphone.stop()
        core.dictationCancel()
        chunker.reset()
        phase = .idle
        partialText = ""
    }

    private func start(mode: Mode) {
        lastError = nil
        partialText = ""
        activeMode = mode
        phase = .starting
        Task {
            let granted = await permissionRequest()
            guard phase == .starting, activeMode == mode else { return }
            guard granted else {
                lastError = String(localized: "Microphone access denied")
                phase = .idle
                return
            }
            let error = core.dictationStart()
            guard error.isEmpty else {
                lastError = error
                phase = .idle
                return
            }
            guard core.dictationBackend() == "whisper" else {
                core.dictationCancel()
                lastError = String(localized: "Whisper unavailable. Check the model in Settings.")
                phase = .idle
                backend = "idle"
                return
            }
            backend = core.dictationBackend()
            chunker.reset()
            phase = .recording
            do {
                try microphone.start { [weak self] samples, _ in
                    Task { @MainActor in
                        self?.consume(samples: samples)
                    }
                }
            } catch {
                core.dictationCancel()
                chunker.reset()
                phase = .idle
                backend = "idle"
                lastError = String(localized: "Could not start the microphone: \(error.localizedDescription)")
            }
        }
    }

    private func consume(samples: [Float]) {
        guard phase == .recording else { return }
        let chunks = chunker.push(samples: samples)
        for chunk in chunks {
            let error = core.dictationIngestPcm(
                pcm: chunk.data,
                sampleRate: UInt32(AudioChunkPipeline.targetSampleRate)
            )
            if !error.isEmpty {
                lastError = error
            }
        }
        partialText = core.dictationText()
    }

    private func stop() {
        phase = .processing
        microphone.stop()
        // Добрать хвост: последние <100 мс ещё не попали в чанк.
        let tail = chunker.flush()
        for chunk in tail {
            let error = core.dictationIngestPcm(
                pcm: chunk.data,
                sampleRate: UInt32(AudioChunkPipeline.targetSampleRate)
            )
            if !error.isEmpty {
                lastError = error
            }
        }
        chunker.reset()
        let result = core.dictationStop()
        backend = "idle"
        phase = .idle
        partialText = ""
        if !result.error.isEmpty {
            lastError = result.error
            return
        }
        let text = result.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else {
            lastError = String(localized: "No speech recognized")
            return
        }
        switch activeMode {
        case .paste:
            deliver(text: text)
        case .note:
            saveVoiceNote(text: text)
        }
    }

    private func saveVoiceNote(text: String) {
        let title = String(localized: "Voice note") + " " + Self.timestampLabel()
        let id = core.createNote(title: title, body: text)
        guard !id.isEmpty else {
            lastError = String(localized: "Could not save the note")
            return
        }
        lastNoteID = id
    }

    private func deliver(text: String) {
        lastPastedText = text
        let pasteboard = NSPasteboard.general
        let previous = pasteboard.string(forType: .string)
        pasteboard.clearContents()
        pasteboard.setString(text, forType: .string)
        guard AXIsProcessTrusted() else {
            // Буфер уже содержит текст: человек вставит вручную. Это не
            // успешная вставка, и молчать о ней нельзя.
            lastError = String(localized: "Accessibility access is needed to paste automatically — the text is on the clipboard")
            return
        }
        guard let source = CGEventSource(stateID: .hidSystemState),
              let down = CGEvent(keyboardEventSource: source, virtualKey: 9, keyDown: true),
              let up = CGEvent(keyboardEventSource: source, virtualKey: 9, keyDown: false)
        else {
            lastError = String(localized: "Could not paste — the text is on the clipboard")
            return
        }
        down.flags = .maskCommand
        up.flags = .maskCommand
        down.post(tap: .cghidEventTap)
        up.post(tap: .cghidEventTap)
        // Восстанавливаем прежний буфер после того, как цель успела
        // прочитать наш текст. Только строку: чужие форматы не трогаем.
        if let previous {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                let current = pasteboard.string(forType: .string)
                guard current == text else { return }
                pasteboard.clearContents()
                pasteboard.setString(previous, forType: .string)
            }
        }
    }

    private static func timestampLabel() -> String {
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .short
        return formatter.string(from: Date())
    }
}
