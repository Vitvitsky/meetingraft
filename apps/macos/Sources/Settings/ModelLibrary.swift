import SwiftUI

struct ModelLibrary: View {
    @Environment(ProviderSettingsStore.self) private var store
    @State private var adding = false
    @State private var initialEngine: LlmEngine = .ollama
    @State private var editing: ModelProfile?
    @State private var deleting: ModelProfile?
    @State private var failed = false

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            HStack {
                Text("Choose one model for summaries and emails.").foregroundStyle(Theme.textSecondary)
                Spacer()
                Button("Add model", systemImage: "plus") { initialEngine = .ollama; adding = true }.buttonStyle(.themedPrimary)
            }
            group(false)
            if store.canPolish {
                Toggle("Polish the transcript during rebuild", isOn: Bindable(store).polish)
            }
            group(true)
            Text("Cloud summaries and emails require confirmation each time. Audio stays on this Mac.")
                .font(Theme.Text.bodySmall).foregroundStyle(Theme.textSecondary)
        }
        .sheet(isPresented: $adding) { ProfileEditor(initialEngine: initialEngine) }
        .sheet(item: $editing) { ProfileEditor(existing: $0) }
        .confirmationDialog("Delete this connection and its saved key?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil }}), presenting: deleting) { item in
            Button("Delete connection", role: .destructive) { failed = !store.remove(item) }
        }
        .alert("Keychain operation failed", isPresented: $failed) {}
    }

    private func group(_ cloud: Bool) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            Text(cloud ? String(localized: "Cloud models") : String(localized: "On this Mac")).font(Theme.Text.title)
            if !cloud {
                row(String(localized: "Built-in templates"), String(localized: "No language model required"), "doc.text", store.llmEngine == .builtinTemplates) { store.choose(.builtinTemplates) }
            }
            ForEach(store.profiles.filter { $0.engine.isCloud == cloud }) { item in
                row(item.name, [item.engine.displayName, item.model, item.address].filter { !$0.isEmpty }.joined(separator: " · "), cloud ? "cloud" : "cpu", store.activeID == item.id, item: item) { store.activate(item) }
            }
            if cloud, !store.profiles.contains(where: \.engine.isCloud) {
                Button { initialEngine = .openAI; adding = true } label: {
                    Label("OpenAI  ·  Claude  ·  Gemini  ·  DeepSeek", systemImage: "plus.circle")
                        .foregroundStyle(Theme.accent).frame(maxWidth: .infinity, alignment: .leading).padding(Theme.Space.md).outlinedPanel()
                }.buttonStyle(.plain)
            }
            if !cloud {
                row(String(localized: "Local backend"), String(localized: "Model catalog from the local API"), "server.rack", store.llmEngine == .backend) { store.choose(.backend) }
            }
        }
    }

    private func row(_ title: String, _ detail: String, _ symbol: String, _ selected: Bool, item: ModelProfile? = nil, action: @escaping () -> Void) -> some View {
        HStack(spacing: Theme.Space.sm) {
            Button(action: action) {
                HStack(spacing: Theme.Space.md) {
                    Image(systemName: symbol).font(Theme.Text.headline).frame(width: 32, height: 32).foregroundStyle(Theme.accent).background(Theme.accentBackground, in: RoundedRectangle(cornerRadius: 8))
                    VStack(alignment: .leading, spacing: 4) {
                        Text(title).font(Theme.Text.headline).foregroundStyle(Theme.textPrimary)
                        Text(detail).font(Theme.Text.bodySmall).foregroundStyle(Theme.textSecondary).lineLimit(2).help(detail)
                    }
                    Spacer()
                    Image(systemName: selected ? "checkmark.circle.fill" : "circle").font(Theme.Text.headline).foregroundStyle(selected ? Theme.accent : Theme.textTertiary)
                }.contentShape(Rectangle())
            }.buttonStyle(.plain).accessibilityAddTraits(selected ? .isSelected : [])
            if let item {
                Menu {
                    Button("Edit connection") { editing = item }
                    Button("Delete connection", role: .destructive) { deleting = item }
                } label: { Image(systemName: "ellipsis") }.menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize().help("Edit connection")
            }
        }.padding(Theme.Space.md)
            .background(selected ? Theme.rowHighlight : Theme.surfaceRoot, in: RoundedRectangle(cornerRadius: 10))
            .overlay(RoundedRectangle(cornerRadius: 10).stroke(selected ? Theme.accent : Theme.outline))
    }
}

private struct ProfileEditor: View {
    @Environment(ProviderSettingsStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let existing: ModelProfile?
    @State private var draft: ModelProfile
    @State private var key = ""
    @State private var error = ""
    init(existing: ModelProfile? = nil, initialEngine: LlmEngine = .ollama) {
        self.existing = existing
        _draft = State(initialValue: existing ?? ModelProfile(engine: initialEngine))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            Text(existing == nil ? String(localized: "Add model") : String(localized: "Edit connection")).font(Theme.Text.page)
            if existing == nil {
                ForEach([false, true], id: \.self) { cloud in
                    Text(cloud ? String(localized: "Cloud models") : String(localized: "On this Mac")).font(Theme.Text.headline)
                    HStack {
                        ForEach(store.llmEngines.filter { $0.needsModel && $0.isCloud == cloud }) { engine in
                            Button {
                                guard draft.engine != engine else { return }
                                draft = ModelProfile(engine: engine)
                                key = ""; error = ""
                            } label: { Chip(text: engine.displayName, isSelected: draft.engine == engine) }.buttonStyle(.plain)
                        }
                    }
                }
            } else { Text(draft.engine.displayName).foregroundStyle(Theme.textSecondary) }
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 14) {
                GridRow { Text("Connection name"); TextField("", text: $draft.name) }
                GridRow { Text("Model ID"); TextField("", text: $draft.model) }
                if draft.engine.needsUrl {
                    GridRow { Text("Service URL"); TextField("", text: $draft.address) }
                } else {
                    GridRow { Text("API key"); SecureField("", text: $key) }
                }
            }.textFieldStyle(.roundedBorder)
            Text(draft.engine.isCloud ? (existing == nil ? String(localized: "Save key in Keychain on this Mac.") : String(localized: "Leave blank to keep the saved key. The app starts in local mode.")) : String(localized: "Use the loaded model ID and local server URL without /v1."))
                .foregroundStyle(Theme.textSecondary).font(Theme.Text.bodySmall).fixedSize(horizontal: false, vertical: true)
            if !error.isEmpty { Text(error).foregroundStyle(Theme.error) }
            HStack {
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button("Save connection") {
                    if let message = store.save(draft, key: key) { error = message } else { key = ""; dismiss() }
                }.buttonStyle(.themedPrimary).keyboardShortcut(.defaultAction)
            }
        }.padding(Theme.Space.page).frame(width: 520).background(Theme.surfaceRoot)
    }
}
