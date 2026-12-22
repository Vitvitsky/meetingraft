import AppKit
import SwiftUI

/// Содержимое пункта в строке меню (ТЗ редизайна §4.7).
///
/// Пока главное окно свёрнуто ради накладки, строка меню — единственный
/// способ вернуться к приложению и остановить запись, если накладка
/// потерялась за чужим окном.
struct MenuBarView: View {
    let isRecording: Bool
    let detectedApp: MeetingApp?
    let microphoneInUseBy: String?
    let onToggleRecording: () -> Void
    let onOpenWindow: () -> Void
    @Environment(DictationController.self) private var dictation

    var body: some View {
        if let detectedApp, !isRecording {
            Text("\(detectedApp.displayName) is running")
            Button("Record this meeting") {
                onToggleRecording()
            }
        } else if let microphoneInUseBy, !isRecording {
            Text("Microphone is in use")
            Button("Record this meeting") {
                onToggleRecording()
            }
        }

        Button(isRecording ? "Stop recording" : "Start recording") {
            onToggleRecording()
        }
        .keyboardShortcut("r", modifiers: [.command, .shift])

        Divider()

        if dictation.phase == .recording, dictation.activeMode == .paste {
            Button("Stop dictation") {
                dictation.toggle(mode: .paste)
            }
        } else {
            Button("Start dictation") {
                dictation.toggle(mode: .paste)
            }
            .disabled(dictation.isBusy)
        }

        if dictation.phase == .recording, dictation.activeMode == .note {
            Button("Stop voice note") {
                dictation.toggle(mode: .note)
            }
        } else {
            Button("New voice note") {
                dictation.toggle(mode: .note)
            }
            .disabled(dictation.isBusy)
        }

        if let error = dictation.lastError {
            Text(error)
        }

        Divider()

        Button("Open MeetingRaft") {
            onOpenWindow()
        }

        Divider()

        Button("Quit") {
            NSApplication.shared.terminate(nil)
        }
        .keyboardShortcut("q")
    }
}

/// Значок в строке меню по состоянию.
///
/// Значок обязан отличаться формой, а не только цветом: в монохромной
/// строке меню цвет не передаётся вовсе.
enum MenuBarIcon {
    static func systemImage(isRecording: Bool, hasDetectedMeeting: Bool) -> String {
        if isRecording {
            return "record.circle.fill"
        }
        return hasDetectedMeeting ? "waveform.badge.exclamationmark" : "waveform"
    }
}
