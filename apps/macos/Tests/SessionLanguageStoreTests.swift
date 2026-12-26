@testable import MeetingRaft
import XCTest

final class SessionLanguageStoreTests: XCTestCase {
    func testDefaultPrimaryIsRussian() throws {
        let suite = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = SessionLanguageStore(defaults: defaults)
        XCTAssertEqual(store.primary, .ru)
        store.primary = .en
        XCTAssertEqual(SessionLanguageStore(defaults: defaults).primary, .en)
    }

    func testAllowedLanguagesAreRuEnEs() {
        let store = SessionLanguageStore()
        XCTAssertEqual(store.allowed, [.ru, .en, .es])
    }
}
