import SwiftUI

struct LiveCaptionsView: View {
    @Bindable var viewModel: LiveCaptionsViewModel
    @Bindable var capture: AudioCaptureCoordinator
    @Environment(TranslationSettingsStore.self) private var translationStore
    @Environment(ProviderSettingsStore.self) private var providerStore
    @Environment(HostTranslationBridge.self) private var translationBridge
    let primaryLanguage: SpeechLanguage

    private var isLive: Bool {
        capture.isRecording || viewModel.isLiveSession
    }

    var body: some View {
        VStack(spacing: Theme.Space.md) {
            PageTitle(isLive ? "Recording" : "New meeting") {
                Toggle("Agenda", isOn: $viewModel.showsAgenda).toggleStyle(.button)

                if isLive {
                    Button("Stop recording", systemImage: "stop.fill") {
                        viewModel.stopLive(capture: capture)
                    }
                    .buttonStyle(.themedDestructive)
                } else {
                    Button("Start recording", systemImage: "mic.fill") {
                        Task {
                            await viewModel.startLive(capture: capture, translation: translationStore, stt: providerStore)
                        }
                    }
                    .buttonStyle(.themedPrimary)
                    .keyboardShortcut("r", modifiers: [.command, .shift])
                }
            }
            .layoutPriority(1)
            if !isLive {
                TextField("Meeting title", text: $viewModel.meetingTitle)
                    .font(Theme.Text.row)
                    .textFieldStyle(.plain)
                    .padding(Theme.Space.sm)
                    .outlinedPanel()
            } else if !viewModel.meetingTitle.isEmpty {
                Text(viewModel.meetingTitle).font(Theme.Text.title).lineLimit(1)
            }
            if !viewModel.agendaError.isEmpty {
                HStack {
                    Text(viewModel.agendaError).foregroundStyle(Theme.error)
                    Button("Retry saving notes") { viewModel.savePendingAgenda() }
                }
            }
            VStack(spacing: 0) {
                header
                levelMeter
            }
            .background(Theme.surface)
            .outlinedPanel()
            .layoutPriority(1)
            HStack(alignment: .top, spacing: Theme.Space.md) {
                if viewModel.showsAgenda {
                    MeetingAgenda(items: $viewModel.agenda)
                }
                VStack(spacing: 0) {
                    controls
                    Divider().overlay(Theme.outline)
                    captionStage
                    statusBar
                }
                .outlinedPanel()
            }
            if let error = capture.lastError {
                Text(error)
                    .font(Theme.Text.body)
                    .foregroundStyle(Theme.error)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .layoutPriority(1)
            }
        }
        .padding(Theme.Space.page)
        .background(Theme.surfaceRoot)
        .onAppear {
            viewModel.applyTranslationSettings(translationStore)
        }
        // Уход с вкладки не останавливает запись: оболочка
        // меняет содержимое при переключении раздела, и запись обрывалась
        // на полуслове у человека, который просто открыл глоссарий.
        // Запись прекращает только явное действие — кнопка, меню, строка меню.
        // Демо-поток здесь свой: он живёт этим экраном и ничего не пишет.
        .onDisappear {
            viewModel.stopDemo()
        }
        .onChange(of: translationStore.enabled) { _, _ in
            viewModel.applyTranslationSettings(translationStore)
        }
        .onChange(of: translationStore.target) { _, _ in
            viewModel.applyTranslationSettings(translationStore)
        }
    }

    // MARK: - Шапка

    private var header: some View {
        HStack(spacing: Theme.Space.sm) {
            if isLive {
                StatusBadge(text: "REC", kind: .recording, showsDot: true)
            }
            Chip(text: primaryLanguage.rawValue.uppercased(), isSelected: true)
            TimelineView(.periodic(from: .now, by: 1)) { _ in
                Text(elapsedText)
                    .font(Theme.Text.mono(size: 13))
                    .foregroundStyle(Theme.textSecondary)
            }
            Spacer()
            if !capture.systemAudioAvailable, isLive {
                SystemAudioUnavailableBadge(status: capture.systemAudioStatus)
            }
            // До записи здесь же говорится о разрешениях — и только если
            // есть что сказать. Место то же, что у плашки во время
            // записи: состояние захвата человек ищет в одном углу.
            if !isLive {
                CaptureReadinessBadge(readiness: capture.readiness)
            }
        }
        .padding(.horizontal, Theme.Space.md)
        .padding(.vertical, Theme.Space.sm)
        .background(Theme.surface)
    }

    /// Длительность сессии; вне записи — прочерк, а не ноль: ноль
    /// читается как «идёт, но ничего не пишется».
    private var elapsedText: String {
        guard let started = viewModel.sessionStartedAt else { return "—:—" }
        let seconds = max(0, Int(Date().timeIntervalSince(started)))
        return String(format: "%02d:%02d", seconds / 60, seconds % 60)
    }

    // MARK: - Субтитры

    private var captionStage: some View {
        HStack(spacing: 0) {
            stage(lines: viewModel.feedLines, placeholder: placeholderText)
            if translationStore.enabled {
                Divider().overlay(Theme.borderSubtle)
                VStack(spacing: Theme.Space.sm) {
                    stage(
                        lines: viewModel.feedTranslationLines,
                        placeholder: translationPlaceholder
                    )
                    if translationBridge.state.canDownload {
                        Button(String(localized: "Download language")) {
                            translationBridge.requestDownload()
                        }
                        .buttonStyle(.themedPrimary)
                        .padding(.bottom, Theme.Space.md)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// Лента прокручивается внутри себя и прижата к низу: свежая реплика
    /// всегда видна, а высота блока не зависит от длины текста.
    private func stage(lines: [CaptionLine], placeholder: String) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                if lines.isEmpty {
                    Text(placeholder)
                        .font(Theme.Text.bodyLarge)
                        .foregroundStyle(Theme.textSecondary)
                } else {
                    ForEach(lines) { line in
                        captionLine(line)
                    }
                }
            }
            .frame(maxWidth: 740, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .center)
            .padding(Theme.Space.lg)
        }
        .defaultScrollAnchor(lines.isEmpty ? .center : .bottom)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func captionLine(_ line: CaptionLine) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.xxs) {
            // Подпись говорящего осмысленна только когда пишутся оба
            // канала; в монологе она лишний шум.
            if capture.systemAudioAvailable {
                Text(line.speaker.label)
                    .font(Theme.Text.caption.weight(.semibold))
                    .foregroundStyle(line.speaker == .you ? Theme.accent : Theme.info)
            }
            Text(line.text)
                .font(Theme.Text.large)
                .foregroundStyle(line.phase == .partial ? Theme.textSecondary : Theme.textPrimary)
                // Без предела строк одна длинная реплика требовала всю
                // высоту окна и выдавливала кнопки.
                .lineLimit(4)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(
            capture.systemAudioAvailable
                ? "\(line.speaker.label): \(line.text)"
                : line.text
        )
    }

    private var placeholderText: String {
        isLive
            ? String(localized: "Listening…")
            : String(localized: "Press Start to capture the meeting")
    }

    /// Причину пустой колонки показываем вместо нейтральной заглушки.
    private var translationPlaceholder: String {
        translationBridge.state.columnMessage
            ?? String(localized: "Translation appears here")
    }

    // MARK: - Управление

    private var controls: some View {
        HStack(spacing: Theme.Space.sm) {
            Label("Live Captions", systemImage: "captions.bubble")
                .font(Theme.Text.row)
            Spacer()
            Toggle(String(localized: "Translate"), isOn: Bindable(translationStore).enabled)
                .toggleStyle(.switch)
                .font(Theme.Text.body)
                .foregroundStyle(Theme.textSecondary)

            if translationStore.enabled {
                Picker("", selection: Bindable(translationStore).target) {
                    ForEach(SpeechLanguage.allCases.filter { $0 != primaryLanguage }) { language in
                        Text(language.displayName).tag(language)
                    }
                }
                .labelsHidden()
                .frame(width: 140)
            }
        }
        .padding(.horizontal, Theme.Space.md)
        .padding(.vertical, Theme.Space.sm)
    }

    // MARK: - Индикатор входа

    private var levelMeter: some View {
        TimelineView(.periodic(from: .now, by: 1)) { _ in
            VStack(spacing: Theme.Space.xs) {
                channelMeter("Microphone", level: capture.inputLevel, missing: capture.missingBuffers(.mic))
                if capture.systemAudioAvailable {
                    channelMeter("System audio", level: capture.systemLevel, missing: capture.missingBuffers(.system))
                }
            }
        }
        .padding(.horizontal, Theme.Space.md)
        .padding(.bottom, Theme.Space.sm)
    }

    private func channelMeter(_ name: LocalizedStringKey, level: Double, missing: Bool) -> some View {
        HStack(spacing: Theme.Space.sm) {
            Text(name)
                .frame(minWidth: 130, alignment: .leading)
                .foregroundStyle(Theme.textTertiary)
            if missing {
                Label("No audio buffers", systemImage: "exclamationmark.triangle")
                    .foregroundStyle(Theme.warning)
                Spacer()
            } else {
                ProgressView(value: level)
                    .tint(level > 0.9 ? Theme.warning : Theme.accent)
                    .accessibilityLabel(Text(name))
            }
        }
        .font(Theme.Text.bodySmall)
    }

    // MARK: - Строка состояния

    private var statusBar: some View {
        HStack {
            Text(engineDescription)
                .font(Theme.Text.mono(size: 11))
                .foregroundStyle(Theme.textTertiary)
            Spacer()
            if translationStore.enabled {
                if !viewModel.translationIssue.isEmpty {
                    Text(viewModel.translationIssue)
                        .font(Theme.Text.mono(size: 11))
                        .foregroundStyle(Theme.warning)
                        .textSelection(.enabled)
                } else if let message = translationBridge.state.columnMessage {
                    Text(message)
                        .font(Theme.Text.mono(size: 11))
                        .foregroundStyle(Theme.warning)
                } else if !viewModel.effectiveTranslationBackend.isEmpty {
                    Text(viewModel.effectiveTranslationBackend)
                        .font(Theme.Text.mono(size: 11))
                        .foregroundStyle(Theme.textTertiary)
                }
            }
        }
        .padding(.horizontal, Theme.Space.md)
        .padding(.vertical, Theme.Space.xs)
        .background(Theme.surface)
    }

    /// Латентность здесь намеренно не показывается: в продукте она не
    /// измеряется, а рисовать правдоподобное число — врать.
    private var engineDescription: String {
        switch capture.sttBackend {
        case "whisper": String(localized: "Whisper · on-device")
        case "mock": String(localized: "Placeholder engine — no model installed")
        default: String(localized: "Idle")
        }
    }
}
