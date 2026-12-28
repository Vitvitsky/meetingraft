import SwiftUI

/// Окно настроек: список разделов слева, содержимое справа.
///
/// До этого всё лежало в одном `Form` длиной в экран с лишним, а
/// заголовки секций ссылались на номера ADR — внутренние документы, о
/// которых пользователь не знает. Разделы из ТЗ редизайна §3.2.
struct SettingsView: View {
    @Environment(SessionLanguageStore.self) private var languageStore
    @Environment(TranslationSettingsStore.self) private var translationStore
    @Environment(ProviderSettingsStore.self) private var providerStore
    @Environment(AppearanceSettingsStore.self) private var appearanceStore

    @State private var selection: SettingsSection = .general
    @State private var model = SettingsModel()

    var body: some View {
        HStack(spacing: 0) {
            VStack(spacing: Theme.Space.xxs) {
                ForEach(SettingsSection.allCases) { section in
                    NavigationRow(title: section.title, icon: section.systemImage, selected: selection == section) {
                        selection = section
                    }
                }
                Spacer()
            }
            .padding(.horizontal, Theme.Space.sm)
            .padding(.vertical, Theme.Space.lg)
            .frame(width: Theme.Layout.sidebar)
            .background(Theme.surface)
            Divider().overlay(Theme.outline)
            ScrollView {
                VStack(alignment: .leading, spacing: Theme.Space.lg) {
                    Text(selection.title).font(Theme.Text.page)
                    content
                }
                .padding(Theme.Space.page)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(Theme.surfaceRoot)
            .navigationTitle("Settings")
        }
        .frame(minWidth: 800, minHeight: 520)
        .tint(Theme.accent)
        .preferredColorScheme(appearanceStore.colorScheme)
        .onAppear {
            model.load(providerStore: providerStore)
            model.applyLanguage(languageStore.primary)
            model.applyPostCallModel(providerStore.finalModel)
        }
        .onChange(of: languageStore.primary) { _, value in model.applyLanguage(value) }
        .onChange(of: providerStore.finalModel) { _, value in model.applyPostCallModel(value)
        }
        .onChange(of: providerStore.selectedSttModelId) { _, _ in
            model.applySttPreference(providerStore)
        }
        .onChange(of: providerStore.postCallRecognizer) { _, recognizer in
            model.applyPostCallRecognizer(recognizer)
        }
        .onChange(of: providerStore.apiBaseUrl) { _, _ in
            model.applyProviderConfig(providerStore)
        }
        .onChange(of: providerStore.apiToken) { _, _ in
            model.applyProviderConfig(providerStore)
        }
        .onChange(of: providerStore.llmEngine) { _, engine in
            model.applyProviderConfig(providerStore)
            if engine.needsBackendModelPicker {
                Task { await model.refreshBackendLlmModels(providerStore) }
            }
        }
        .onChange(of: providerStore.llmModelId) { _, _ in
            model.applyProviderConfig(providerStore)
        }
        .onChange(of: providerStore.llmProviderId) { _, _ in
            model.applyProviderConfig(providerStore)
        }
        .onChange(of: providerStore.llmBaseUrl) { _, _ in
            model.applyProviderConfig(providerStore)
        }
    }

    @ViewBuilder
    private var content: some View {
        switch selection {
        case .general:
            GeneralSettingsSection()
        case .audio:
            AudioSettingsSection()
        case .sttEngine:
            SttSettingsSection(model: model)
        case .translation:
            TranslationSettingsSection()
        case .llm:
            LlmSettingsSection(model: model)
        case .backend:
            BackendSettingsSection(model: model)
        case .data:
            AudioRetentionSection(model: model)

            DataSettingsSection(model: model)
        }
    }
}
