import SwiftUI

/// Точка входа приложения MeetingRaft.
@main
struct MeetingRaftApp: App {
    @State private var languageStore = SessionLanguageStore()
    @State private var translationStore = TranslationSettingsStore()
    @State private var providerStore = ProviderSettingsStore()
    @State private var presenceStore = PresenceSettingsStore()
    @State private var appearanceStore = AppearanceSettingsStore()
    @State private var detector = MeetingDetector()
    /// Общее состояние записи для строки меню: сама запись живёт в
    /// координаторе внутри окна, сюда попадает только флаг.
    @State private var recordingBridge = RecordingBridge()
    /// Общий для окна и Settings: состояние перевода нужно обоим, а ядро
    /// живёт в главном окне и привязывается к мосту на его появлении.
    @State private var translationBridge = HostTranslationBridge()

    var body: some Scene {
        // Мост перевода живёт на уровне App и привязан к одному ядру:
        // второе окно создало бы второе ядро, и перевод первого окна молча
        // остался бы пустым. Поэтому главная сцена однооконная.
        Window("MeetingRaft", id: "main") {
            AppShellView()
                .environment(languageStore)
                .environment(translationStore)
                .environment(providerStore)
                .environment(presenceStore)
                .environment(appearanceStore)
                .environment(recordingBridge)
                .environment(translationBridge)
                .task {
                    detector.start()
                }
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1200, height: 750)
        .commands {
            SessionCommands()
        }

        MenuBarExtra {
            MenuBarView(
                isRecording: recordingBridge.isRecording,
                detectedApp: detector.detected,
                onToggleRecording: { recordingBridge.toggle?() },
                onOpenWindow: { recordingBridge.openWindow?() }
            )
        } label: {
            Image(
                systemName: MenuBarIcon.systemImage(
                    isRecording: recordingBridge.isRecording,
                    hasDetectedMeeting: detector.detected != nil
                )
            )
        }

        Settings {
            SettingsView()
                .environment(languageStore)
                .environment(translationStore)
                .environment(providerStore)
                .environment(presenceStore)
                .environment(appearanceStore)
                .environment(translationBridge)
        }
    }
}

/// Команды меню Session.
struct SessionCommands: Commands {
    @FocusedValue(\.startCaptions) private var startCaptions

    var body: some Commands {
        CommandMenu("Session") {
            Button("Start Demo Captions") {
                startCaptions?()
            }
            .keyboardShortcut("r", modifiers: [.command])
        }
    }
}
