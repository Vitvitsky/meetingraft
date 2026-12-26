@testable import MeetingRaft
import XCTest

@MainActor
final class ProviderSettingsStoreTests: XCTestCase {
    func testTwoLocalProfilesSurviveRestartAndStayIndependent() throws {
        let suite = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = ProviderSettingsStore(defaults: defaults)
        var a = ModelProfile(engine: .ollama)
        var b = ModelProfile(engine: .ollama)
        a.name = "A"
        b.name = "B"
        b.model = "B"
        b.address = "http://localhost:9000"
        XCTAssertNil(store.save(a, key: ""))
        XCTAssertNil(store.save(b, key: ""))
        store.chooseFinalModel(.largeV3Turbo)
        store.selectedSttModelId = .base
        let next = ProviderSettingsStore(defaults: defaults)
        XCTAssertEqual(next.profiles, [a, b])
        XCTAssertEqual(next.llmEngine, .builtinTemplates)
        XCTAssertEqual(next.selectedSttModelId, .base)
        XCTAssertEqual(next.finalModel, .largeV3Turbo)
        next.activate(a)
        next.polish = true
        next.activate(b)
        XCTAssertFalse(next.polish)
        XCTAssertEqual(next.llmBaseUrl, b.address)
        XCTAssertEqual(next.llmModelId, b.model)
        b.model = "modified"
        XCTAssertNil(next.save(b, key: ""))
        XCTAssertEqual(next.llmModelId, "modified")
        XCTAssertTrue(next.remove(b))
        XCTAssertEqual(next.llmEngine, .builtinTemplates)
        XCTAssertEqual(ProviderSettingsStore(defaults: defaults).profiles, [a])
    }

    func testProfilesRejectRemoteAddressAndMigrateLegacyModels() throws {
        let suite = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set("original", forKey: "llm.model.openai")
        let store = ProviderSettingsStore(defaults: defaults)
        XCTAssertEqual(store.profiles.first?.id, "openai")
        var bad = ModelProfile(engine: .lmStudio)
        bad.address = "https://example.org"
        XCTAssertNotNil(store.save(bad, key: ""))
        XCTAssertEqual(store.profiles.count, 1)
    }

    func testCloudPresetsAreIsolatedFromLocalPipeline() throws {
        let suite = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = ProviderSettingsStore(defaults: defaults)
        store.llmEngine = .lmStudio
        XCTAssertEqual(store.llmBaseUrl, "http://127.0.0.1:1234")
        store.llmModelId = "my-local-model"
        for engine in [LlmEngine.openAI, .claude, .deepSeek, .gemini] {
            store.llmEngine = engine
            XCTAssertTrue(engine.isCloud)
            XCTAssertTrue(store.llmBaseUrl.isEmpty)
            XCTAssertFalse(store.llmModelId.isEmpty)
            XCTAssertEqual(engine.localCode, LlmEngine.builtinTemplates.rawValue)
        }
        XCTAssertEqual(ProviderSettingsStore(defaults: defaults).llmEngine, .builtinTemplates)
        store.llmEngine = .lmStudio
        XCTAssertEqual(store.llmModelId, "my-local-model")
        store.llmEngine = .openaiCompat
        XCTAssertEqual(store.llmBaseUrl, "http://127.0.0.1:8000")
    }

    func testAgendaSkipsEmptyQuestionsAndGroupsTasks() {
        XCTAssertEqual(AgendaItem.summary([AgendaItem(question: " ")]), "")
        let task = AgendaItem(question: " Q ", note: "A", outcome: .task)
        XCTAssertEqual(AgendaItem.summary([AgendaItem(), task]), "## " + AgendaItem.Outcome.task.heading + "\n- Q — A")
    }

    func testDefaultsAreLocalFinalAndBuiltinTemplates() {
        let store = ProviderSettingsStore()
        XCTAssertEqual(store.postCallStt, .localFinal)
        XCTAssertEqual(store.llmEngine, .builtinTemplates)
        XCTAssertEqual(store.llmProviderId, "default")
        XCTAssertTrue(store.postCallStt.isAvailable)
        XCTAssertTrue(store.llmEngine.isAvailable)
    }

    func testUnavailablePostCallEngineIsMarked() {
        XCTAssertFalse(PostCallSttEngine.backendWhisperX.isAvailable)
    }

    func testBackendLlmIsAvailableAndSelectable() {
        let store = ProviderSettingsStore()
        XCTAssertTrue(LlmEngine.backend.isAvailable)
        store.llmEngine = .backend
        store.llmModelId = ""
        XCTAssertEqual(store.llmEngine, .backend)
        XCTAssertFalse(LlmEngine.backend.needsUrl)
        XCTAssertEqual(
            store.artifactsPipelineCaption,
            String(localized: "Built from Final · LLM: backend")
        )
    }

    func testBackendCaptionIncludesProviderAndModelWhenSet() {
        let store = ProviderSettingsStore()
        store.llmEngine = .backend
        store.llmProviderId = "openai"
        store.llmModelId = "gpt-4o-mini"
        XCTAssertEqual(
            store.artifactsPipelineCaption,
            String(localized: "Built from Final · LLM: backend (openai · gpt-4o-mini)")
        )
    }

    func testBackendUsesPickerNotFreeTextModel() {
        XCTAssertFalse(LlmEngine.backend.needsModel)
        XCTAssertTrue(LlmEngine.backend.needsBackendModelPicker)
        XCTAssertFalse(LlmEngine.backend.needsUrl)
        XCTAssertTrue(LlmEngine.ollama.needsModel)
        XCTAssertFalse(LlmEngine.ollama.needsBackendModelPicker)
        XCTAssertTrue(LlmEngine.openaiCompat.needsModel)
        XCTAssertFalse(LlmEngine.builtinTemplates.needsModel)
    }

    func testBackendLlmSelectionKeyRoundTrip() {
        let key = BackendLlmSelection.selectionKey(providerId: "default", model: "gemma2")
        XCTAssertEqual(key, "default|gemma2")
        let parsed = BackendLlmSelection.parse(selectionKey: key)
        XCTAssertEqual(parsed?.providerId, "default")
        XCTAssertEqual(parsed?.model, "gemma2")

        let store = ProviderSettingsStore()
        store.selectedBackendLlmId = "openai|gpt-4o-mini"
        XCTAssertEqual(store.llmProviderId, "openai")
        XCTAssertEqual(store.llmModelId, "gpt-4o-mini")
        XCTAssertEqual(store.selectedBackendLlmId, "openai|gpt-4o-mini")
    }

    func testSelectingUnavailablePostCallResetsToLocalFinal() {
        let store = ProviderSettingsStore()
        store.postCallStt = .backendWhisperX
        XCTAssertEqual(store.postCallStt, .localFinal)
    }

    func testOllamaAndOpenAiCompatAreAvailable() {
        let store = ProviderSettingsStore()
        XCTAssertTrue(LlmEngine.ollama.isAvailable)
        XCTAssertTrue(LlmEngine.openaiCompat.isAvailable)
        XCTAssertTrue(LlmEngine.ollama.needsUrl)

        store.llmEngine = .ollama
        XCTAssertEqual(store.llmEngine, .ollama)
        store.llmEngine = .openaiCompat
        XCTAssertEqual(store.llmEngine, .openaiCompat)
    }

    func testArtifactsCaptionNamesFinalAndBuiltInTemplates() {
        let store = ProviderSettingsStore()

        // Сравнение с тем же ключом, а не с куском текста: проверка
        // `contains("builtin")` держалась на написании слова и упала на
        // первом же прогоне, когда оно стало `built-in`. А
        // `contains("Final")` вдобавок зависела от языка машины —
        // по-русски здесь «финала».
        XCTAssertEqual(
            store.artifactsPipelineCaption,
            String(localized: "Built from Final · currently: built-in templates (no LLM)")
        )
    }

    func testExportFolderPathDefault() {
        let store = ProviderSettingsStore()
        XCTAssertTrue(store.exportFolderPath.contains("MeetingRaft"))
    }

    func testDefaultSelectedSttModelIdIsAuto() {
        let store = ProviderSettingsStore()
        XCTAssertEqual(store.selectedSttModelId, .auto)
    }

    func testBackendBlocksArtifactGenerationWhenCatalogEmpty() {
        let store = ProviderSettingsStore()
        store.llmEngine = .backend
        XCTAssertTrue(store.backendLlmModels.isEmpty)
        XCTAssertFalse(store.allowsArtifactGeneration)
        XCTAssertTrue(store.backendCatalogMissingHelp.contains("PROVIDERS_JSON"))
    }

    func testBackendAllowsArtifactGenerationWhenCatalogPresent() {
        let store = ProviderSettingsStore()
        store.llmEngine = .backend
        store.applyBackendModelsCatalog([
            FfiLlmModelRef(providerId: "home", model: "m1", displayName: "One"),
        ])
        XCTAssertTrue(store.allowsArtifactGeneration)
        XCTAssertEqual(store.llmProviderId, "home")
        XCTAssertEqual(store.llmModelId, "m1")
    }

    func testEmptyCatalogRefreshClearsSelection() {
        let store = ProviderSettingsStore()
        store.llmProviderId = "stale"
        store.llmModelId = "old-model"
        store.applyBackendModelsCatalog([])
        XCTAssertTrue(store.backendLlmModels.isEmpty)
        XCTAssertEqual(store.llmProviderId, "")
        XCTAssertEqual(store.llmModelId, "")
        XCTAssertTrue(store.backendLlmModelsMessage.contains("PROVIDERS_JSON"))
    }

    func testCatalogRefreshNetworkErrorKeepsPreviousCache() {
        let store = ProviderSettingsStore()
        let cached = FfiLlmModelRef(providerId: "home", model: "m1", displayName: "One")
        store.applyBackendModelsCatalog([cached])
        store.llmProviderId = "home"
        store.llmModelId = "m1"

        store.applyBackendModelsCatalog([], connectionError: "connection refused")

        XCTAssertEqual(store.backendLlmModels, [cached])
        XCTAssertEqual(store.llmProviderId, "home")
        XCTAssertEqual(store.llmModelId, "m1")
        XCTAssertTrue(store.backendLlmModelsMessage.contains("connection refused"))
        XCTAssertTrue(store.allowsArtifactGeneration)
    }
}

private enum TestProfileKeys: ProfileKeys {
    static func save(_ value: String, for engine: LlmEngine, id: String) -> Bool {
        engine == .openAI && value == "test-key-" + id
    }

    static func remove(_ engine: LlmEngine, id: String) -> Bool {
        engine == .openAI && id == "second"
    }

    static func read(_ engine: LlmEngine, id: String) -> String? {
        engine == .openAI && id == "first" ? "test-key-first" : nil
    }
}

extension ProviderSettingsStoreTests {
    func testIndependentCloudProfilesKeepSecretsOutOfDefaults() throws {
        let suite = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = ProviderSettingsStore(defaults: defaults, keys: TestProfileKeys.self)
        var a = ModelProfile(engine: .openAI, id: "first")
        var b = ModelProfile(engine: .openAI, id: "second")
        b.model = "second-model"
        XCTAssertNil(store.save(a, key: "test-key-first"))
        XCTAssertNotNil(store.save(b, key: ""))
        XCTAssertNil(store.save(b, key: "test-key-second"))
        a.name = "first profile"
        XCTAssertNil(store.save(a, key: ""))
        let data = try XCTUnwrap(defaults.data(forKey: "processing.profiles"))
        XCTAssertFalse(String(decoding: data, as: UTF8.self).contains("test-key-"))
        let next = ProviderSettingsStore(defaults: defaults, keys: TestProfileKeys.self)
        XCTAssertEqual(next.profiles, [a, b])
        XCTAssertNil(next.activeID)
        next.activate(a)
        next.activate(b)
        XCTAssertEqual(next.activeID, b.id)
        XCTAssertEqual(next.llmModelId, b.model)
        XCTAssertFalse(next.remove(a))
        XCTAssertTrue(next.remove(b))
        XCTAssertEqual(next.profiles, [a])
        XCTAssertEqual(next.llmEngine, .builtinTemplates)
    }
}
