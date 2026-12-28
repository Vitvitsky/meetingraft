import Foundation

/// В настройках сохраняется только описание. Ключ связан с неизменяемым
/// идентификатором профиля и хранится отдельно в Связке ключей.
struct ModelProfile: Identifiable, Codable, Equatable {
    let id: String
    let engine: LlmEngine
    var name: String
    var model: String
    var address: String

    init(engine: LlmEngine, id: String = UUID().uuidString) {
        self.id = id
        self.engine = engine
        name = engine.displayName
        model = engine.preset?.model ?? ""
        address = engine.preset?.url ?? ""
    }

    var valid: Bool {
        !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
            !model.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
            validModelAddress(engine: engine.rawValue, baseUrl: address)
    }
}
