import Carbon.HIToolbox
import Foundation

/// Глобальные сочетания клавиш через Carbon `RegisterEventHotKey`.
///
/// Не требует Accessibility: разрешение нужно только на вставку текста
/// в чужое приложение, а не на сам перехват нажатия.
@MainActor
final class GlobalHotKeyCenter {
    static let shared = GlobalHotKeyCenter()

    private var handlers: [UInt32: () -> Void] = [:]
    private var refs: [EventHotKeyRef] = []
    private var nextID: UInt32 = 1
    private var installed = false
    private let signature: OSType = 0x4D52_4B48

    private init() {}

    @discardableResult
    func register(
        keyCode: UInt32,
        modifiers: UInt32,
        handler: @escaping @MainActor () -> Void
    ) -> Bool {
        installIfNeeded()
        let id = nextID
        nextID += 1
        var hotKeyRef: EventHotKeyRef?
        let hotKeyID = EventHotKeyID(signature: signature, id: id)
        let status = RegisterEventHotKey(
            keyCode,
            modifiers,
            hotKeyID,
            GetApplicationEventTarget(),
            0,
            &hotKeyRef
        )
        guard status == noErr, let hotKeyRef else { return false }
        handlers[id] = handler
        refs.append(hotKeyRef)
        return true
    }

    fileprivate func dispatch(_ id: UInt32) {
        handlers[id]?()
    }

    private func installIfNeeded() {
        guard !installed else { return }
        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        var handlerRef: EventHandlerRef?
        InstallEventHandler(
            GetApplicationEventTarget(),
            hotKeyCallback,
            1,
            &eventType,
            nil,
            &handlerRef
        )
        installed = true
    }
}

private func hotKeyCallback(
    _: EventHandlerCallRef?,
    _ event: EventRef?,
    _: UnsafeMutableRawPointer?
) -> OSStatus {
    guard let event else { return noErr }
    var hotKeyID = EventHotKeyID()
    GetEventParameter(
        event,
        EventParamName(kEventParamDirectObject),
        EventParamType(typeEventHotKeyID),
        nil,
        MemoryLayout<EventHotKeyID>.size,
        nil,
        &hotKeyID
    )
    let id = hotKeyID.id
    DispatchQueue.main.async {
        MainActor.assumeIsolated {
            GlobalHotKeyCenter.shared.dispatch(id)
        }
    }
    return noErr
}

/// Коды и модификаторы сочетаний диктовки.
enum DictationHotKey {
    static let pasteKeyCode = UInt32(kVK_ANSI_D)
    static let noteKeyCode = UInt32(kVK_ANSI_N)
    static let modifiers = UInt32(cmdKey | optionKey)
}
