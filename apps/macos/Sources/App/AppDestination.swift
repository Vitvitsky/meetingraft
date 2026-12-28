import Foundation

/// Пункты боковой навигации.
enum AppDestination: String, Hashable, CaseIterable, Identifiable {
    /// Дом приложения — накопленные встречи, а не текущая запись.
    case meetings
    case liveCaptions
    case glossary

    var id: String {
        rawValue
    }

    var title: String {
        switch self {
        case .liveCaptions: String(localized: "Captions")
        case .meetings: String(localized: "Meetings")
        case .glossary: String(localized: "Glossary")
        }
    }

    var systemImage: String {
        switch self {
        case .liveCaptions: "captions.bubble"
        case .meetings: "calendar"
        case .glossary: "book"
        }
    }
}
