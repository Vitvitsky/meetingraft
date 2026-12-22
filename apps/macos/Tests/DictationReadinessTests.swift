@testable import MeetingRaft
import XCTest

@MainActor
final class DictationReadinessTests: XCTestCase {
    func testMissingModelCancelsBeforeMicrophoneAndLeavesNoNote() async {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let core = MeetingCore.withDataRoot(dataRoot: root.path)
        let dictation = DictationController(core: core, permissionRequest: { true })
        dictation.toggle(mode: .note)
        for _ in 0 ..< 50 where dictation.isBusy {
            try? await Task.sleep(nanoseconds: 10_000_000)
        }
        XCTAssertFalse(dictation.isBusy)
        XCTAssertEqual(dictation.lastError, String(localized: "Whisper unavailable. Check the model in Settings."))
        XCTAssertNil(dictation.lastNoteID)
        XCTAssertTrue(core.dictationStart().isEmpty)
        core.dictationCancel()
    }
}
