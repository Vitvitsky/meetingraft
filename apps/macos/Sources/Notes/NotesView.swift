import SwiftUI

/// Заметки: голосовые и текстовые.
struct NotesView: View {
    @Bindable var viewModel: NotesViewModel
    @Environment(DictationController.self) private var dictation

    var body: some View {
        HSplitView {
            VStack(spacing: 0) {
                HStack {
                    Button {
                        viewModel.newNote()
                    } label: {
                        Label("New note", systemImage: "square.and.pencil")
                    }
                    .help("New note")
                    Spacer()
                    Button {
                        viewModel.deleteSelected()
                    } label: {
                        Label("Delete note", systemImage: "trash")
                    }
                    .disabled(!viewModel.canDelete)
                    .help("Delete note")
                }
                .padding(8)
                Divider()
                List(selection: Binding(
                    get: { viewModel.selectedID },
                    set: { if let id = $0 { viewModel.select(id) } }
                )) {
                    ForEach(viewModel.notes, id: \.id) { note in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(note.title.isEmpty ? String(localized: "Untitled note") : note.title)
                                .lineLimit(1)
                            Text(note.body)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                        .tag(note.id)
                    }
                }
                .frame(minWidth: 220)
            }

            VStack(alignment: .leading, spacing: 8) {
                TextField("Note title", text: $viewModel.title)
                    .textFieldStyle(.roundedBorder)
                    .onChange(of: viewModel.title) { _, _ in viewModel.markEdited() }
                TextEditor(text: $viewModel.body)
                    .font(.body)
                    .onChange(of: viewModel.body) { _, _ in viewModel.markEdited() }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                HStack {
                    if dictation.isBusy {
                        Label(dictation.isRecording ? "Dictating…" : "Finishing transcription…", systemImage: "mic.fill")
                            .foregroundStyle(.secondary)
                        if !dictation.partialText.isEmpty {
                            Text(dictation.partialText)
                                .lineLimit(1)
                                .foregroundStyle(.secondary)
                        }
                    }
                    Spacer()
                    Text(viewModel.statusMessage)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Button("Save") {
                        viewModel.save()
                    }
                    .keyboardShortcut("s", modifiers: [.command])
                }
                if let error = dictation.lastError {
                    Text(error)
                        .foregroundStyle(.red)
                        .font(.caption)
                }
                if let error = viewModel.errorMessage {
                    Text(error)
                        .foregroundStyle(.red)
                        .font(.caption)
                }
            }
            .padding(12)
        }
        .onChange(of: dictation.lastNoteID) { _, id in
            guard let id else { return }
            viewModel.reload(selecting: id)
        }
        .onAppear {
            viewModel.reload()
        }
    }
}
