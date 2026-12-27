@testable import MeetingRaft
import XCTest

@MainActor
final class ProviderSettingsStoreTests: XCTestCase {
    func testDesktopAssignmentsReachRecordingCore() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let defaults = try XCTUnwrap(UserDefaults(suiteName: root.lastPathComponent))
        defer { defaults.removePersistentDomain(forName: root.lastPathComponent) }
        let store = ProviderSettingsStore(defaults: defaults)
        let core = MeetingCore.withDataRoot(dataRoot: root.path)
        let file = root.appendingPathComponent("model-profiles-v1.json")
        store.syncDesktopModels(core: core)
        XCTAssertEqual(store.llmEngine, .builtinTemplates)
        let data = """
        {"live":"base","batch":"large-v3-turbo","post":"local","profiles":[
          {"id":"local","name":"Local","model":"test-model","url":"http://127.0.0.1:1234","provider":"lmstudio"}
        ]}
        """
        try Data(data.utf8).write(to: file)
        store.syncDesktopModels(core: core)
        XCTAssertEqual(core.preferredWhisperModel(), "base")
        XCTAssertEqual(core.postCallRecognizer(), "whisper")
        XCTAssertEqual(store.batchWhisperModel, .largeV3Turbo)
        XCTAssertEqual(ProviderSettingsStore(defaults: defaults).postCallRecognizer, .auto)
        XCTAssertEqual(store.llmEngine, .openaiCompat)
        XCTAssertEqual(store.llmModelId, "test-model")
        XCTAssertEqual(store.llmBaseUrl, "http://127.0.0.1:1234")
        try Data("invalid".utf8).write(to: file)
        store.syncDesktopModels(core: core)
        XCTAssertFalse(store.desktopModelError.isEmpty)
        XCTAssertEqual(store.llmModelId, "test-model")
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
