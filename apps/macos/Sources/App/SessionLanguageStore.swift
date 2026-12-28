import Foundation
import Observation

/// Stub политики языка сессии; primary прокидывается в MeetingCore через UI.
@Observable
final class SessionLanguageStore {
    /// Primary language распознавания; по умолчанию русский.
    var primary: SpeechLanguage {
        didSet { defaults.set(primary.rawValue, forKey: "speech.language") }
    }

    private let defaults: UserDefaults
    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        primary = defaults.string(forKey: "speech.language").flatMap(SpeechLanguage.init(rawValue:)) ?? .ru
    }

    /// Разрешённый набор v1.
    let allowed: [SpeechLanguage] = [.ru, .en, .es]
}
