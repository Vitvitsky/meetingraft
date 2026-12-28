import SwiftUI

struct AgendaItem: Identifiable {
    enum Outcome: String, CaseIterable {
        case open, decision, task, deferred

        var heading: String {
            switch self {
            case .open: String(localized: "Open questions")
            case .decision: String(localized: "Decisions")
            case .task: String(localized: "Tasks")
            case .deferred: String(localized: "Deferred")
            }
        }
    }

    let id = UUID()
    var question = ""
    var note = ""
    var outcome: Outcome = .open

    static func summary(_ items: [AgendaItem]) -> String {
        Outcome.allCases.compactMap { outcome -> String? in
            let rows = items.filter { $0.outcome == outcome }.compactMap { item -> String? in
                let parts = [item.question, item.note].map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                    .filter { !$0.isEmpty }
                return parts.isEmpty ? nil : "- " + parts.joined(separator: " — ")
            }
            return rows.isEmpty ? nil : "## " + outcome.heading + "\n" + rows.joined(separator: "\n")
        }.joined(separator: "\n\n")
    }
}

struct MeetingAgenda: View {
    @Binding var items: [AgendaItem]

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            HStack {
                Text("Agenda").font(Theme.Text.title)
                Spacer()
                Button("Add question", systemImage: "plus") {
                    items.append(AgendaItem())
                }.labelStyle(.iconOnly)
            }
            ScrollView {
                VStack(spacing: Theme.Space.sm) {
                    ForEach($items) { $item in
                        VStack(alignment: .leading, spacing: Theme.Space.xs) {
                            TextField("Question", text: $item.question, axis: .vertical)
                                .font(Theme.Text.row)
                            TextField("My note", text: $item.note, axis: .vertical)
                                .lineLimit(2 ... 6)
                            Picker("Outcome", selection: $item.outcome) {
                                ForEach(AgendaItem.Outcome.allCases, id: \.self) { outcome in
                                    Text(outcome.heading).tag(outcome)
                                }
                            }.labelsHidden()
                        }
                        .textFieldStyle(.plain)
                        .padding(Theme.Space.sm)
                        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.Radius.md))
                    }
                }
            }
        }
        .frame(width: Theme.Layout.sidebar)
    }
}
