import Foundation
import SwiftUI

extension FfiMeetingSummary: Identifiable {}

/// Библиотека встреч: список, поиск, переименование, удаление.
struct MeetingsListView: View {
    @Bindable var viewModel: MeetingsViewModel
    /// Нужен детали встречи для пересбора Final; список его не использует.
    let core: MeetingCore

    let isRecording: Bool
    let openCaptions: () -> Void
    @State private var selectedMeeting: FfiMeetingSummary?
    @State private var renaming: FfiMeetingSummary?
    @State private var renameDraft = ""
    @State private var pendingDeletion: FfiMeetingSummary?

    private var isSearchActive: Bool {
        !viewModel.query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        Group {
            if let meeting = selectedMeeting {
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    Button("Meetings", systemImage: "chevron.left") {
                        selectedMeeting = nil
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(Theme.accent)
                    .keyboardShortcut("[", modifiers: .command)
                    Text(viewModel.displayTitle(for: meeting))
                        .font(Theme.Text.page)
                        .lineLimit(1)
                    MeetingDetailView(meeting: meeting, viewModel: viewModel, core: core)
                }
            } else {
                library.onAppear { viewModel.reload() }
            }
        }
        .padding(Theme.Space.page)
        .background(Theme.surfaceRoot)
        .sheet(item: $renaming) { meeting in
            renameSheet(meeting)
        }
        .confirmationDialog(
            "Delete this meeting?",
            isPresented: Binding(
                get: { pendingDeletion != nil },
                set: {
                    if !$0 {
                        pendingDeletion = nil
                    }
                }
            ),
            presenting: pendingDeletion
        ) { meeting in
            Button("Delete", role: .destructive) {
                viewModel.delete(meetingId: meeting.id)
                pendingDeletion = nil
            }
            Button("Cancel", role: .cancel) {
                pendingDeletion = nil
            }
        } message: { _ in
            Text("Audio, live captions, transcripts and artifacts will be removed. This cannot be undone.")
        }
    }

    private var library: some View {
        VStack(spacing: Theme.Space.md) {
            PageTitle("Meetings") {
                Button(action: openCaptions) {
                    if isRecording {
                        Label("Live Captions", systemImage: "waveform")
                    } else {
                        Label("New meeting", systemImage: "plus")
                    }
                }
                .buttonStyle(.themedPrimary)
                .keyboardShortcut("n")
            }
            HStack {
                SearchBox(prompt: String(localized: "Search meetings and transcripts"), query: $viewModel.query)
                if !isSearchActive, !viewModel.meetings.isEmpty {
                    Menu {
                        Picker("Filter", selection: $viewModel.filter) {
                            ForEach(MeetingsFilter.allCases) { item in
                                let label = "\(item.title)  \(viewModel.count(for: item))"
                                Text(label).tag(item)
                            }
                        }.pickerStyle(.inline)
                    } label: {
                        Label(viewModel.filter.title, systemImage: "line.3.horizontal.decrease.circle")
                    }
                    .menuStyle(.borderlessButton)
                    .fixedSize()
                }
            }
            if isSearchActive {
                searchResults
            } else {
                meetingList
            }
        }
        .onChange(of: isRecording) { _, recording in
            if !recording { viewModel.reload() }
        }
    }

    private var meetingList: some View {
        let meetings = viewModel.filteredMeetings()
        return ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(meetings) { meeting in
                    Button { selectedMeeting = meeting } label: {
                        meetingRow(meeting)
                    }
                    .buttonStyle(LibraryRowStyle())
                    .contextMenu {
                        Button("Rename") {
                            renameDraft = viewModel.displayTitle(for: meeting)
                            renaming = meeting
                        }
                        Button("Delete", role: .destructive) {
                            pendingDeletion = meeting
                        }
                    }
                    if meeting.id != meetings.last?.id {
                        Divider().overlay(Theme.outline)
                    }
                }
            }
            .outlinedPanel()
        }
        .overlay {
            if viewModel.meetings.isEmpty {
                ContentUnavailableView("No meetings yet", systemImage: "calendar",
                                       description: Text("Finished recordings show up here"))
            } else if meetings.isEmpty {
                Button("Show all meetings") { viewModel.filter = .all }
                    .buttonStyle(.themedSecondary)
            }
        }
    }

    private var searchResults: some View {
        let matches = viewModel.matchingTitles
        return ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(matches) { meeting in
                    Button { selectedMeeting = meeting } label: {
                        meetingRow(meeting)
                    }
                    .buttonStyle(LibraryRowStyle())
                    Divider()
                }
                ForEach(viewModel.searchHits, id: \.refId) { hit in
                    let meeting = viewModel.meetings.first { $0.id == hit.meetingId }
                    Button { selectedMeeting = meeting } label: {
                        searchRow(hit, meeting: meeting)
                    }
                    .buttonStyle(LibraryRowStyle())
                    .disabled(meeting == nil)
                    Divider()
                }
            }
            .outlinedPanel()
        }
        .overlay {
            if viewModel.isSearching, matches.isEmpty {
                ProgressView()
            } else if viewModel.searchHits.isEmpty, matches.isEmpty {
                ContentUnavailableView.search(text: viewModel.query)
            }
        }
    }

    private func meetingRow(_ meeting: FfiMeetingSummary) -> some View {
        HStack(spacing: Theme.Space.md) {
            Image(systemName: "calendar").font(Theme.Text.title).foregroundStyle(Theme.accent)
            VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                Text(viewModel.displayTitle(for: meeting))
                    .font(Theme.Text.row)
                    .foregroundStyle(Theme.textPrimary)
                    .lineLimit(1)
                HStack(spacing: Theme.Space.xs) {
                    Text(meetingDate(meeting.startedAtMs))
                    if meeting.hasFinal {
                        Image(systemName: "text.document").help("Final")
                    }
                    if meeting.artifactCount > 0 {
                        Label(String(meeting.artifactCount), systemImage: "doc.on.doc")
                    }
                }
            }
            Spacer()
            if let duration = viewModel.duration(for: meeting) {
                Text(duration.formatted(.units(allowed: [.hours, .minutes, .seconds], width: .abbreviated, maximumUnitCount: 2)))
                    .fixedSize()
            }
            Image(systemName: "chevron.right").foregroundStyle(Theme.accent)
        }
        .font(Theme.Text.body)
        .foregroundStyle(Theme.textSecondary)
    }

    private func searchRow(_ hit: FfiSearchHit, meeting: FfiMeetingSummary?) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(meeting.map(viewModel.displayTitle) ?? hit.meetingId)
                    .font(.headline)
                    .lineLimit(1)
                Spacer()
                Text(sectionLabel(hit.kind))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Text(hit.snippet)
                .font(.callout)
                .foregroundStyle(.secondary)
                .lineLimit(3)
        }
        .padding(.vertical, 4)
    }

    /// Куда ведёт результат — совпадает с вкладками детали встречи.
    private func sectionLabel(_ kind: String) -> String {
        switch kind {
        case "final": String(localized: "Final")
        case "artifact": String(localized: "Artifacts")
        default: String(localized: "Live")
        }
    }

    private func renameSheet(_ meeting: FfiMeetingSummary) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Rename meeting")
                .font(.title3)
            TextField("Title", text: $renameDraft)
                .textFieldStyle(.roundedBorder)
                .onSubmit { commitRename(meeting) }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { renaming = nil }
                Button("Save") { commitRename(meeting) }
                    .keyboardShortcut(.defaultAction)
                    .disabled(renameDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding()
        .frame(width: 380)
    }

    private func commitRename(_ meeting: FfiMeetingSummary) {
        viewModel.rename(meetingId: meeting.id, title: renameDraft)
        renaming = nil
    }

    private func meetingDate(_ timestampMs: UInt64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(timestampMs) / 1000)
        return date.formatted(date: .abbreviated, time: .shortened)
    }
}
