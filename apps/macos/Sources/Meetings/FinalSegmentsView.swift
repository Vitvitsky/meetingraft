import AppKit
import SwiftUI

/// Final по сегментам: имя участника, тайм-код, текст.
///
/// Переназначение живёт прямо здесь — там, где ошибка и видна. Уводить
/// его на отдельный экран значило бы заставлять человека помнить номер
/// реплики.
struct FinalSegmentsView: View {
    @Bindable var viewModel: SpeakerAttributionViewModel
    @State private var player = SegmentAudioPlayer()
    /// Какая реплика сейчас играет.
    @State private var playingIndex: UInt32?

    @State private var selectedIndex: UInt32?
    @State private var search = ""
    @State private var confirmingPromotion = false
    @Environment(SessionLanguageStore.self) private var language

    @State private var channel = ""

    var body: some View {
        let matches = viewModel.filteredSegments(search, channel: channel)
        let selected = matches.first { $0.index == selectedIndex } ?? matches.first
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            if !viewModel.unappliedEdits.isEmpty {
                UnappliedEditsBanner(
                    edits: viewModel.unappliedEdits,
                    onPlay: { edit in
                        player.play(fragment: viewModel.audioFragment(
                            channelCode: edit.channel,
                            startMs: edit.startMs,
                            endMs: edit.endMs
                        ))
                    },
                    onCopy: { edit in
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(edit.editedText, forType: .string)
                    },
                    onDismiss: { viewModel.dismissUnapplied(id: $0.id) }
                )
                .padding(.horizontal, Theme.Space.sm)
            }
            HStack(alignment: .top, spacing: Theme.Space.md) {
                VStack(spacing: Theme.Space.xs) {
                    HStack {
                        SearchBox(prompt: String(localized: "Find a line or speaker"), query: $search)
                        Picker("Audio track", selection: $channel) {
                            Text("All tracks").tag("")
                            Text("Microphone").tag("mic")
                            Text("System audio").tag("system")
                        }.labelsHidden().fixedSize()
                    }.disabled(viewModel.editingIndex != nil)
                    ScrollView {
                        LazyVStack(spacing: Theme.Space.xxs) {
                            ForEach(matches, id: \.index) { line in
                                row(line, highlighted: selected?.index == line.index)
                            }
                        }
                    }
                    .overlay {
                        if matches.isEmpty { ContentUnavailableView.search(text: search) }
                    }
                }
                if let selected {
                    Divider()
                    ScrollView {
                        inspector(selected)
                    }
                    .frame(width: Theme.Layout.sidebar)
                }
            }
        }
        .onDisappear {
            player.stop()
            viewModel.cancelEdit()
        }
    }

    private func row(_ line: FfiFinalSegment, highlighted: Bool) -> some View {
        let playing = playingIndex == line.index && player.isPlaying
        return HStack(alignment: .top, spacing: Theme.Space.xs) {
            if viewModel.audioAvailable {
                Button {
                    if playing {
                        player.stop()
                    } else {
                        let fragment = viewModel.audioFragment(for: line)
                        guard fragment.sampleRate > 0, !fragment.pcm.isEmpty else {
                            viewModel.reportMissingFragment()
                            return
                        }
                        playingIndex = line.index
                        if !player.play(fragment: fragment) { viewModel.reportMissingFragment() }
                    }
                } label: {
                    Image(systemName: playing ? "stop.circle.fill" : "play.circle")
                        .font(Theme.Text.headline)
                }
                .buttonStyle(.plain)
                .foregroundStyle(Theme.accent)
                .help(playing ? "Stop" : "Play this line")
                .accessibilityLabel(playing ? Text("Stop") : Text("Play the line"))
            }
            Button {
                selectedIndex = line.index
            } label: {
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    HStack(spacing: Theme.Space.xs) {
                        Circle().fill(line.channel == "mic" ? Theme.success : Theme.accent).frame(width: 8, height: 8)
                        Text(SpeakerFormat.timecode(ms: line.startMs)).font(Theme.Text.mono())
                        Text(line.speakerName.isEmpty ? SpeakerFormat.channelLabel(line.channel) : line.speakerName)
                            .lineLimit(1)
                        if line.source == .human { Image(systemName: "person.crop.circle.badge.checkmark").help("edit") }
                        if line.source == .voiceprint { Image(systemName: "waveform").help("voice") }
                        if line.textEdited { Image(systemName: "pencil").help("text") }
                    }
                    .font(Theme.Text.body)
                    .foregroundStyle(Theme.textSecondary)
                    Text(line.text)
                        .font(Theme.Text.bodyLarge)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(viewModel.editingIndex != nil && viewModel.editingIndex != line.index)
        }
        .padding(Theme.Space.sm)
        .background(highlighted ? Theme.rowHighlight : Theme.surfaceRoot)
        .outlinedPanel()
    }

    private func inspector(_ line: FfiFinalSegment) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            Text("Who is speaking?").font(Theme.Text.title)
            if !viewModel.speakers.isEmpty {
                Picker("Speaker", selection: Binding(get: { line.speakerId }, set: {
                    viewModel.assignSegment(index: line.index, to: $0)
                })) {
                    if line.speakerId.isEmpty { Text("Unnamed").tag("").disabled(true) }
                    ForEach(viewModel.speakers, id: \.id) { speaker in
                        Text(speaker.displayName).tag(speaker.id)
                    }
                }.pickerStyle(.radioGroup).labelsHidden()
            }
            Button("Add speaker", systemImage: "plus") {
                viewModel.addSpeaker(primaryLanguage: language.primary.rawValue)
            }.buttonStyle(.link)
            if line.source == .human {
                Button("Back to the channel") { viewModel.unpinSegment(index: line.index) }
            }
            Divider()
            Text(SpeakerFormat.timecode(ms: line.startMs)).font(Theme.Text.mono())
            if viewModel.editingIndex == line.index {
                TextEditor(text: $viewModel.draftText)
                    .font(Theme.Text.bodyLarge)
                    .scrollContentBackground(.hidden)
                    .padding(Theme.Space.xs)
                    .frame(minHeight: 116)
                    .outlinedPanel()
                    .onExitCommand { viewModel.cancelEdit() }
                HStack {
                    Button("Apply") { viewModel.commitEdit() }
                        .buttonStyle(.themedPrimary)
                        .disabled(viewModel.draftText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    Button("Cancel") { viewModel.cancelEdit() }.buttonStyle(.plain)
                }
            } else {
                Text(line.text).textSelection(.enabled).font(Theme.Text.bodyLarge)
                Button("Edit", systemImage: "pencil") { viewModel.beginEdit(index: line.index) }
                    .buttonStyle(.themedPrimary)
                if line.textEdited {
                    let segment = line
                    Text("was: \(segment.originalText)").foregroundStyle(Theme.textSecondary)
                    Button("Restore original") { viewModel.revertToOriginal(index: line.index) }
                }
                if viewModel.canPromote(index: line.index) {
                    Button("Replace everywhere") { confirmingPromotion = true }
                        .confirmationDialog("Replace everywhere", isPresented: $confirmingPromotion) {
                            Button("Replace everywhere", role: .destructive) {
                                viewModel.promoteTerm(index: line.index)
                            }
                        } message: {
                            Text("Every match in this meeting will be replaced. Each changed line gets your edit mark, and undoing them is one at a time.")
                        }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.trailing, Theme.Space.xs)
    }
}
