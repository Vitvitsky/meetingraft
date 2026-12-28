import Foundation
import Security

/// У каждого облачного подключения свой ключ. Никогда не передаём его через
/// общую конфигурацию ядра, настройки перевода или локальный HTTP.
protocol ProfileKeys {
    static func save(_ value: String, for engine: LlmEngine, id: String) -> Bool
    static func remove(_ engine: LlmEngine, id: String) -> Bool
    static func read(_ engine: LlmEngine, id: String) -> String?
}

enum CloudCredentials: ProfileKeys {
    private static func query(_ engine: LlmEngine, id: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: "com.vitvitsky.meetingraft.artifacts",
         kSecAttrAccount as String: id == engine.rawValue ? engine.rawValue : engine.rawValue + "." + id]
    }

    static func save(_ value: String, for engine: LlmEngine, id: String) -> Bool {
        let key = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard engine.isCloud, !key.isEmpty else { return false }
        let match = query(engine, id: id)
        let fields: [String: Any] = [
            kSecValueData as String: Data(key.utf8),
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
        ]
        let status = SecItemUpdate(match as CFDictionary, fields as CFDictionary)
        if status == errSecItemNotFound {
            return SecItemAdd(match.merging(fields) { _, value in value } as CFDictionary, nil) == errSecSuccess
        }
        return status == errSecSuccess
    }

    static func remove(_ engine: LlmEngine, id: String) -> Bool {
        guard engine.isCloud else { return false }
        let status = SecItemDelete(query(engine, id: id) as CFDictionary)
        return status == errSecSuccess || status == errSecItemNotFound
    }

    static func read(_ engine: LlmEngine, id: String) -> String? {
        guard engine.isCloud else { return nil }
        var match = query(engine, id: id)
        match[kSecReturnData as String] = true
        var item: CFTypeRef?
        guard SecItemCopyMatching(match as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }
}

struct CloudRequest: Identifiable {
    let id = UUID()
    let profileID: String
    let profileName: String
    let source: FfiFinalTranscript
    let kind: FfiArtifactKind
    let engine: LlmEngine
    let model: String
}
