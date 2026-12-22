import Foundation
import Observation

/// Список и редактор заметок.
@Observable
@MainActor
final class NotesViewModel {
    private(set) var notes: [FfiNote] = []
    var selectedID: String?
    var title = ""
    var body = ""
    private(set) var statusMessage = ""
    private(set) var errorMessage: String?

    private let core: MeetingCore
    private var isDirty = false

    init(core: MeetingCore) {
        self.core = core
        reload()
    }

    var canDelete: Bool {
        selectedID != nil
    }

    func reload(selecting id: String? = nil) {
        notes = core.listNotes()
        if let id, notes.contains(where: { $0.id == id }) {
            selectedID = id
            loadSelected()
            return
        }
        if let selectedID, notes.contains(where: { $0.id == selectedID }) {
            if !isDirty {
                loadSelected()
            }
            return
        }
        if let first = notes.first {
            selectedID = first.id
            loadSelected()
        } else {
            selectedID = nil
            title = ""
            body = ""
            isDirty = false
        }
    }

    func select(_ id: String) {
        guard selectedID != id else { return }
        selectedID = id
        loadSelected()
    }

    func newNote() {
        let id = core.createNote(title: "", body: "")
        guard !id.isEmpty else {
            errorMessage = String(localized: "Could not create the note")
            return
        }
        isDirty = false
        reload(selecting: id)
    }

    func markEdited() {
        isDirty = true
        statusMessage = String(localized: "Unsaved changes")
    }

    func save() {
        guard let id = selectedID else {
            newNote()
            return
        }
        let error = core.saveNote(id: id, title: title, body: body)
        guard error.isEmpty else {
            errorMessage = error
            return
        }
        isDirty = false
        statusMessage = String(localized: "Saved")
        reload(selecting: id)
    }

    func deleteSelected() {
        guard let id = selectedID else { return }
        let error = core.deleteNote(id: id)
        guard error.isEmpty else {
            errorMessage = error
            return
        }
        selectedID = nil
        isDirty = false
        reload()
    }

    private func loadSelected() {
        guard let selectedID, let note = core.getNote(id: selectedID) else {
            title = ""
            body = ""
            isDirty = false
            return
        }
        title = note.title
        body = note.body
        isDirty = false
        statusMessage = ""
    }
}
