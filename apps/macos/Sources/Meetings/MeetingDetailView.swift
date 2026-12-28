import AppKit
import Foundation
import SwiftUI

/// Сохранённые live/final данные и post-call артефакты встречи.
struct MeetingDetailView: View {
    let meeting: FfiMeetingSummary
    @Bindable var viewModel: MeetingsViewModel
    @Environment(ProviderSettingsStore.self) private var providerStore
    @Environment(SessionLanguageStore.self) private var languageStore

    @State private var section: MeetingDetailSection = .artifacts
    @State private var rebuildLanguage: SpeechLanguage = .ru
    @State private var showingRebuild = false
    @State private var approval: CloudRequest?
    @State private var confirmingAudioDeletion = false
    @State private var rebuild: FinalRebuildViewModel
    @State private var attribution: SpeakerAttributionViewModel

    init(meeting: FfiMeetingSummary, viewModel: MeetingsViewModel, core: MeetingCore) {
        self.meeting = meeting
        self.viewModel = viewModel
        _rebuild = State(initialValue: FinalRebuildViewModel(core: core))
        _attribution = State(initialValue: SpeakerAttributionViewModel(core: core))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            HStack(spacing: Theme.Space.sm) {
                Text(viewModel.displayTitle(for: meeting))
                    .font(Theme.Text.page)
                    .lineLimit(1)
                    .help(viewModel.displayTitle(for: meeting))
                Spacer()
                Button("Create email", systemImage: "envelope") {
                    generate(.followUp)
                }
                .buttonStyle(.themedPrimary)
                .disabled(!canGenerateArtifacts || viewModel.isGeneratingArtifact)
                Menu {
                    Button("Export to Markdown") { exportMarkdown() }
                    Button("Choose folder…") { chooseExportFolderAndExport() }
                } label: {
                    Label("Export", systemImage: "square.and.arrow.up")
                }
                .fixedSize()
                .help(exportHelp)
                .disabled(viewModel.finalTranscript == nil)
            }
            HStack {
                HStack(spacing: 0) {
                    ForEach([MeetingDetailSection.artifacts, .final, .speakers]) { tab in
                        Button(tab.title) { section = tab }
                            .buttonStyle(.plain)
                            .font(Theme.Text.navigation)
                            .padding(.horizontal, Theme.Space.sm)
                            .padding(.vertical, Theme.Space.xs)
                            .foregroundStyle(section == tab ? Theme.textOnStatus : Theme.textPrimary)
                            .background(section == tab ? Theme.accent : .clear, in: RoundedRectangle(cornerRadius: Theme.Radius.md))
                            .accessibilityAddTraits(section == tab ? .isSelected : [])
                    }
                }
                .padding(Theme.Space.xxs)
                .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.Radius.md))
                Spacer()
                Menu {
                    Button(MeetingDetailSection.live.title) { section = .live }
                    Button(MeetingDetailSection.compare.title) { section = .compare }
                    Divider()
                    audioRow
                } label: {
                    Label("More", systemImage: "ellipsis.circle")
                }.fixedSize()
            }
            if !viewModel.exportStatusMessage.isEmpty {
                Text(viewModel.exportStatusMessage).font(Theme.Text.bodySmall).textSelection(.enabled)
            }
            if section == .live || section == .compare {
                Text(section.title).font(Theme.Text.title)
            }
            switch section {
            case .live:
                liveCaptions
            case .final:
                finalTranscript
            case .compare:
                comparePanel
            case .speakers:
                speakersPanel
            case .artifacts:
                artifacts
            }
        }
        .sheet(isPresented: $showingRebuild) {
            VStack(alignment: .leading, spacing: Theme.Space.md) {
                Text("Rebuild Final").font(Theme.Text.title)
                Text("Which language was spoken?").foregroundStyle(Theme.textSecondary)
                Picker("Language", selection: $rebuildLanguage) {
                    ForEach(languageStore.allowed) { lang in Text(lang.displayName).tag(lang) }
                }.labelsHidden().pickerStyle(.segmented)
                Text(rebuild.label(language: rebuildLanguage, store: providerStore)).font(Theme.Text.bodySmall)
                HStack {
                    Button("Cancel") { showingRebuild = false }.keyboardShortcut(.cancelAction)
                    Spacer()
                    Button("Rebuild Final") {
                        showingRebuild = false
                        applyProviderConfig()
                        rebuild.start(meetingId: meeting.id, language: rebuildLanguage, store: providerStore)
                    }.buttonStyle(.themedPrimary).keyboardShortcut(.defaultAction)
                }
            }.padding(Theme.Space.page).frame(width: 420).background(Theme.surfaceRoot)
        }
        .sheet(item: $approval) { request in
            CloudApprovalView(request: request) {
                Task { await viewModel.generateApproved(request) }
            }
        }
        .onAppear {
            applyProviderConfig()
            viewModel.reload(meetingId: meeting.id)
            reloadAttribution()
            rebuild.attach(meetingId: meeting.id)
        }
        .onDisappear {
            rebuild.stopPolling()
        }
        // Движок меняют в окне Settings — это другая сцена, но тот же
        // стор, поэтому изменение видно здесь. Пересбор идёт на этом
        // ядре, и без повторного применения выбор до него не доедет.
        .onChange(of: providerStore.postCallRecognizer) { _, _ in
            applyProviderConfig()
        }
        .onChange(of: viewModel.selectedFinalVersion) { _, _ in
            reloadAttribution()
        }
        .onChange(of: section) { _, newValue in
            switch newValue {
            // Правки в Final и Speakers переписывают текст транскрипта, а
            // признак отставания артефакта считается при чтении. Без
            // перечитывания плашка появилась бы только при повторном
            // заходе во встречу — то есть почти никогда.
            case .artifacts:
                viewModel.reload(meetingId: meeting.id)
            // Обе вкладки читают одни данные, и переключение — самый
            // частый момент, когда они могли разойтись: имя участника
            // правят на одной, реплики смотрят на другой. Перечитывание
            // на входе снимает вопрос, кто кого догоняет.
            case .final, .speakers:
                reloadAttribution()
            default:
                break
            }
        }
        .onChange(of: rebuild.state) { _, newValue in
            // Проход закончился — перечитываем: появилась новая версия.
            if newValue == "succeeded" {
                viewModel.reload(meetingId: meeting.id)
                reloadAttribution()
            }
        }
        .confirmationDialog(
            "Delete the recording of this meeting?",
            isPresented: $confirmingAudioDeletion,
            titleVisibility: .visible
        ) {
            Button("Delete recording", role: .destructive) {
                viewModel.deleteAudio(meetingId: meeting.id)
                reloadAttribution()
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(
                "The transcript, edits and artifacts stay. The audio itself cannot be restored: playing a line and rebuilding the transcript will no longer be possible."
            )
        }
        .alert(
            "Meetings error",
            isPresented: Binding(
                get: { viewModel.errorMessage != nil },
                set: {
                    if !$0 {
                        viewModel.dismissError()
                    }
                }
            )
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(viewModel.errorMessage ?? "")
        }
        .alert(
            "Attribution error",
            isPresented: Binding(
                get: { attribution.errorMessage != nil },
                set: {
                    if !$0 {
                        attribution.dismissError()
                    }
                }
            )
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(attribution.errorMessage ?? "")
        }
    }

    /// Строка про запись: размер и удаление, либо факт, что её уже нет.
    ///
    /// Второе — то, ради чего заводилась метка: без неё пропавшая кнопка
    /// прослушивания выглядела бы поломкой, а не следствием решения
    /// человека (Epic 22).
    @ViewBuilder
    private var audioRow: some View {
        if meeting.audioDeletedAtMs > 0 {
            Label(
                "Recording deleted \(Self.deletionDate.string(from: date(meeting.audioDeletedAtMs)))",
                systemImage: "waveform.slash"
            )
            .font(Theme.Text.caption)
            .foregroundStyle(.secondary)
        } else {
            let bytes = viewModel.audioBytes(meetingId: meeting.id)
            if bytes > 0 {
                HStack {
                    Label(Self.sizeText(bytes), systemImage: "waveform")
                        .font(Theme.Text.caption)
                        .foregroundStyle(.secondary)
                    Spacer()
                    Button("Delete recording") { confirmingAudioDeletion = true }
                        .buttonStyle(.link)
                }
            }
        }
    }

    private static let deletionDate: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .none
        return formatter
    }()

    private func date(_ milliseconds: UInt64) -> Date {
        Date(timeIntervalSince1970: Double(milliseconds) / 1000)
    }

    private static func sizeText(_ bytes: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file)
    }

    /// Версия для атрибуции — та же, чьё тело показано на экране.
    /// Правило живёт в модели: см. `effectiveFinalVersion`.
    private func reloadAttribution() {
        attribution.load(meetingId: meeting.id, version: viewModel.effectiveFinalVersion)
    }

    private var liveCaptions: some View {
        VStack(spacing: 0) {
            provenanceBanner(
                // `provenanceBanner` берёт `String`, а не
                // `LocalizedStringKey`: без обёртки строка не
                // локализуется, сколько бы ключей ни завели.
                String(localized: "Source: Live STT · not used for Brief / Follow-up")
            )
            List(viewModel.captions, id: \.id) { caption in
                switch caption.phase {
                case .partial:
                    Text(caption.text)
                        .italic()
                        .foregroundStyle(.secondary)
                case .final:
                    Text(caption.text)
                }
            }
            .overlay {
                if viewModel.captions.isEmpty {
                    ContentUnavailableView(
                        "The live transcript is empty",
                        systemImage: "captions.bubble"
                    )
                }
            }
        }
    }

    private var speakersPanel: some View {
        VStack(spacing: 0) {
            provenanceBanner(speakersProvenance)
            SpeakersPanelView(
                viewModel: attribution,
                primaryLanguage: languageStore.primary.rawValue
            )
        }
    }

    /// Provenance говорит, откуда взялась атрибуция: по дорожкам она
    /// точна, вручную — ровно настолько, насколько её проставили.
    private var speakersProvenance: String {
        attribution.hasSegments
            ? String(localized: "Attribution by recorded channel · manual edits are kept")
            : String(localized: "Manual labels · channel attribution appears once Final is rebuilt")
    }

    private var finalTranscript: some View {
        VStack(spacing: 0) {
            HStack {
                if !viewModel.finalVersions.isEmpty { finalVersionPicker }
                rebuildBar
            }
            if !rebuild.provenance.isEmpty { provenanceBanner(finalProvenance) }
            if viewModel.finalVersions.isEmpty {
                ContentUnavailableView(
                    "No final transcript available",
                    systemImage: "doc.text.magnifyingglass"
                )
            } else {
                Divider()
                finalBody
            }
        }
    }

    /// Версии до re-ASR (ADR-011) сегментов не имеют — показываем их
    /// абзацами, а не пустым списком.
    @ViewBuilder
    private var finalBody: some View {
        if attribution.hasSegments {
            FinalSegmentsView(viewModel: attribution).id(viewModel.effectiveFinalVersion)
        } else {
            VStack(spacing: 0) {
                noSegmentsNote
                ScrollView {
                    Text(markdown(viewModel.selectedFinalBody))
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding()
                }
            }
        }
    }

    /// Почему у этой версии нельзя править текст и слушать реплики.
    ///
    /// Без этой строки экран просто показывает сплошной текст вместо
    /// списка реплик, и выглядит это как «правка отключилась». Разница
    /// между «здесь нечего править» и «сломалось» человеку изнутри
    /// приложения не видна — значит, её надо назвать.
    private var noSegmentsNote: some View {
        Label(
            attribution.audioAvailable ? String(localized: "This version was assembled from live captions: it has no lines, so editing text and playback are unavailable. Rebuilding Final gives them — the button above.") : String(localized: "No audio available for rebuilding or playback."),
            systemImage: "info.circle"
        )
        .font(Theme.Text.caption)
        .foregroundStyle(Theme.textSecondary)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal)
        .padding(.vertical, Theme.Space.xs)
    }

    /// Provenance называет то, что фактически отработало: после
    /// настоящего прохода — его, до него — честную сборку из live-финалов.
    private var finalProvenance: String {
        rebuild.provenance.isEmpty
            ? String(localized: "Source: Live finals + glossary · input for Brief / Follow-up")
            : String(localized: "Source: \(rebuild.provenance) · input for Brief / Follow-up")
    }

    private var rebuildBar: some View {
        HStack(spacing: 12) {
            if rebuild.isRunning {
                ProgressView(value: rebuild.fraction)
                    .frame(width: 140)
                Button("Cancel") { rebuild.cancel() }
            } else if attribution.audioAvailable {
                Button("Rebuild Final", systemImage: "arrow.clockwise") {
                    rebuildLanguage = languageStore.primary
                    showingRebuild = true
                }
                .help("Re-transcribe the stored audio with a larger model")
            }
            if !rebuild.statusText.isEmpty {
                Text(rebuild.statusText)
                    .font(.caption)
                    .foregroundStyle(rebuild.state == "failed" ? Color.red : Color.secondary)
                    .textSelection(.enabled)
            }
            Spacer()
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
    }

    private var comparePanel: some View {
        HSplitView {
            VStack(spacing: 0) {
                provenanceBanner("Live finals")
                let liveText = viewModel.liveFinalsText(from: viewModel.captions)
                ScrollView {
                    Text(liveText)
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding()
                }
                .overlay {
                    if liveText.isEmpty {
                        ContentUnavailableView(
                            "Live finals are empty",
                            systemImage: "captions.bubble"
                        )
                    }
                }
            }
            .frame(minWidth: 220)

            VStack(spacing: 0) {
                provenanceBanner("Final")
                if viewModel.finalVersions.isEmpty {
                    ContentUnavailableView(
                        "No final transcript available",
                        systemImage: "doc.text.magnifyingglass"
                    )
                } else {
                    finalVersionPicker
                    Divider()
                    ScrollView {
                        Text(markdown(viewModel.selectedFinalBody))
                            .textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding()
                    }
                }
            }
            .frame(minWidth: 220)
        }
    }

    private var finalVersionPicker: some View {
        Picker("Final version", selection: $viewModel.selectedFinalVersion) {
            ForEach(viewModel.finalVersions, id: \.version) { transcript in
                Text(finalVersionLabel(transcript)).tag(Optional(transcript.version))
            }
        }
        .pickerStyle(.menu)
        .padding(.horizontal)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Метка picker: `v{N} · {short date/time}` из `createdAtMs`.
    private func finalVersionLabel(_ transcript: FfiFinalTranscript) -> String {
        "v\(transcript.version) · \(shortDateTime(fromMs: transcript.createdAtMs))"
    }

    private func shortDateTime(fromMs timestampMs: UInt64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(timestampMs) / 1000)
        return date.formatted(date: .numeric, time: .shortened)
    }

    private func generate(_ kind: FfiArtifactKind) {
        section = .artifacts
        applyProviderConfig()
        viewModel.reload(meetingId: meeting.id)
        if providerStore.llmEngine.isCloud {
            guard let source = viewModel.finalTranscript, let id = providerStore.activeID else { return }
            approval = CloudRequest(profileID: id, profileName: providerStore.profiles.first { $0.id == id }?.name ?? providerStore.llmEngine.displayName, source: source, kind: kind, engine: providerStore.llmEngine, model: providerStore.llmModelId)
        } else {
            Task { await viewModel.generate(meetingId: meeting.id, kind: kind) }
        }
    }

    private var artifacts: some View {
        VStack(spacing: 0) {
            HStack(spacing: Theme.Space.sm) {
                let icon = providerStore.llmEngine.isCloud ? "cloud" : "desktopcomputer"
                Label(providerStore.artifactsPipelineCaption, systemImage: icon)
                    .font(Theme.Text.body)
                    .foregroundStyle(Theme.textSecondary)
                Spacer()
                if viewModel.isGeneratingArtifact {
                    ProgressView().controlSize(.small)
                    Text("Generating…")
                } else {
                    Button("Generate Brief", systemImage: "text.document") { generate(.brief) }
                        .buttonStyle(.themedSecondary)
                        .help(generateHelp)
                        .disabled(!canGenerateArtifacts)
                }
            }
            .padding(.vertical, Theme.Space.xs)
            if let catalogHelp = backendCatalogGenerateHelp {
                Text(catalogHelp)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal)
                    .padding(.bottom, 8)
            }

            if viewModel.artifacts.isEmpty {
                ContentUnavailableView {
                    Label("Meeting summary", systemImage: "text.document")
                } description: {
                    Text("Generate a brief from the latest transcript or review the speaker labels first.")
                } actions: {
                    Button("Review transcript") { section = .final }
                        .buttonStyle(.themedSecondary)
                }
            } else {
                artifactBody
            }
        }
    }

    private var canGenerateArtifacts: Bool {
        viewModel.finalTranscript != nil && providerStore.allowsArtifactGeneration
    }

    private var backendCatalogGenerateHelp: String? {
        guard providerStore.llmEngine == .backend, !providerStore.allowsArtifactGeneration else {
            return nil
        }
        return providerStore.backendCatalogMissingHelp
    }

    private var generateHelp: String {
        if viewModel.finalTranscript == nil {
            return String(localized: "A Final transcript is required")
        }
        if let backendCatalogGenerateHelp {
            return backendCatalogGenerateHelp
        }
        return String(localized: "Build an artifact from Final")
    }

    private var exportHelp: String {
        viewModel.finalTranscript == nil
            ? String(localized: "A Final transcript is required")
            : String(localized: "Export Final and artifacts to \(providerStore.exportFolderPath)")
    }

    private var exportStatusColor: Color {
        viewModel.exportStatusMessage.hasPrefix("Exported") ? .secondary : .red
    }

    private func expandedExportFolderURL() -> URL {
        let path = NSString(string: providerStore.exportFolderPath).expandingTildeInPath
        return URL(fileURLWithPath: path, isDirectory: true)
    }

    private func exportMarkdown(to folderURL: URL? = nil) {
        let url = folderURL ?? expandedExportFolderURL()
        _ = viewModel.exportMarkdown(
            meetingId: meeting.id,
            startedAtMs: meeting.startedAtMs,
            folderURL: url
        )
    }

    private func chooseExportFolderAndExport() {
        guard let url = DirectoryPicker.chooseDirectory(prompt: "Export") else { return }
        providerStore.exportFolderPath = url.path
        exportMarkdown(to: url)
    }

    @ViewBuilder
    private var artifactBody: some View {
        if let artifact = viewModel.selectedArtifact {
            VStack(spacing: 0) {
                HStack {
                    Menu {
                        ForEach(viewModel.artifacts, id: \.id) { saved in
                            Button(artifactTitle(saved) + " · " + artifactDate(saved.createdAtMs)) {
                                viewModel.selectArtifact(saved)
                            }
                        }
                    } label: {
                        Text(artifactTitle(artifact) + " · " + artifactDate(artifact.createdAtMs))
                    }
                    .fixedSize()
                    Spacer()
                    Button("Copy", systemImage: "doc.on.doc") {
                        copy(artifact.bodyMarkdown)
                    }
                }
                .padding()

                if artifact.isStale {
                    stalenessBanner(artifact)
                }

                Divider()

                ScrollView {
                    SummaryBlocks(markdown: artifact.bodyMarkdown)
                }
            }
        } else {
            ContentUnavailableView(
                "Pick an artifact",
                systemImage: "doc.text"
            )
        }
    }

    /// Транскрипт изменился после сборки артефакта.
    ///
    /// Пересборка предлагается, но не делается сама: текст мог быть уже
    /// отправлен или доработан руками, и молча его переписать — та же
    /// ошибка, что и молча оставить расхождение.
    private func stalenessBanner(_ artifact: FfiArtifact) -> some View {
        HStack(spacing: Theme.Space.sm) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(Theme.warning)
            VStack(alignment: .leading, spacing: 2) {
                Text("Built before the transcript was edited")
                    .font(.caption.weight(.semibold))
                Text(stalenessDetail(artifact))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("Rebuild") {
                generate(artifact.kind)
            }
            .disabled(!canGenerateArtifacts || viewModel.isGeneratingArtifact)
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(Theme.warning.opacity(0.12))
    }

    /// Что именно разошлось: другая версия Final или правка внутри той же.
    private func stalenessDetail(_ artifact: FfiArtifact) -> String {
        guard let current = viewModel.finalTranscript else {
            return String(localized: "The transcript text changed after it was built")
        }
        if artifact.sourceVersion != current.version {
            return String(localized: "Built from version \(Int(artifact.sourceVersion)), now \(Int(current.version))")
        }
        return String(localized: "Same version, but the text was edited after it was built")
    }

    private func provenanceBanner(_ text: String) -> some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal)
            .padding(.vertical, 8)
            .background(Color.primary.opacity(0.04))
    }

    private func applyProviderConfig() {
        viewModel.applyProviderConfig(
            apiBaseUrl: providerStore.apiBaseUrl,
            apiToken: providerStore.apiToken,
            llmEngineCode: providerStore.llmEngine.localCode,
            llmModelId: providerStore.llmModelId,
            llmBaseUrl: providerStore.llmBaseUrl,
            llmProviderId: providerStore.llmProviderId,
            postCallRecognizerCode: providerStore.postCallRecognizer.rawValue
        )
    }

    private func markdown(_ source: String) -> AttributedString {
        (try? AttributedString(markdown: source)) ?? AttributedString(source)
    }

    private func artifactTitle(_ artifact: FfiArtifact) -> String {
        if artifact.templateId == "manual.agenda" { return String(localized: "Agenda") }
        return switch artifact.kind {
        case .brief:
            String(localized: "Meeting summary")
        case .followUp:
            String(localized: "Follow-up")
        }
    }

    private func artifactDate(_ timestampMs: UInt64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(timestampMs) / 1000)
        return date.formatted(date: .abbreviated, time: .shortened)
    }

    private func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}

private enum MeetingDetailSection: String, CaseIterable, Identifiable {
    case live
    case final
    case compare
    case speakers
    case artifacts

    var id: String {
        rawValue
    }

    var title: String {
        switch self {
        case .live:
            String(localized: "Live Captions")
        case .final:
            String(localized: "Transcript")
        case .compare:
            String(localized: "Compare")
        case .speakers:
            String(localized: "Participants")
        case .artifacts:
            String(localized: "Summary")
        }
    }
}
