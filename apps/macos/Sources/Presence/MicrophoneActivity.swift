import AppKit
import CoreAudio
import Foundation

/// Кто сейчас читает микрофон — по Core Audio process objects.
///
/// Это тот же слой, что у захвата системного звука: процесс, у которого
/// `kAudioProcessPropertyIsRunningInput == 1`. Свой процесс исключается —
/// иначе диктовка или собственная запись выглядели бы чужой встречей.
enum MicrophoneActivity {
    /// Bundle id процессов, которые сейчас читают микрофон.
    static func activeInputBundleIDs(excludingPID: pid_t = getpid()) -> [String] {
        let system = AudioObjectID(kAudioObjectSystemObject)
        var address = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyProcessObjectList,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(system, &address, 0, nil, &size) == noErr else {
            return []
        }
        let count = Int(size) / MemoryLayout<AudioObjectID>.size
        guard count > 0 else { return [] }
        var objects = [AudioObjectID](repeating: 0, count: count)
        guard AudioObjectGetPropertyData(system, &address, 0, nil, &size, &objects) == noErr else {
            return []
        }

        var result: [String] = []
        for object in objects {
            var running: UInt32 = 0
            var runningSize = UInt32(MemoryLayout<UInt32>.size)
            var runningAddress = AudioObjectPropertyAddress(
                mSelector: kAudioProcessPropertyIsRunningInput,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            guard AudioObjectGetPropertyData(object, &runningAddress, 0, nil, &runningSize, &running)
                == noErr, running != 0
            else { continue }

            var pid: pid_t = 0
            var pidSize = UInt32(MemoryLayout<pid_t>.size)
            var pidAddress = AudioObjectPropertyAddress(
                mSelector: kAudioProcessPropertyPID,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            guard AudioObjectGetPropertyData(object, &pidAddress, 0, nil, &pidSize, &pid) == noErr
            else { continue }
            if pid == excludingPID { continue }

            var bundleRef: Unmanaged<CFString>?
            var bundleSize = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
            var bundleAddress = AudioObjectPropertyAddress(
                mSelector: kAudioProcessPropertyBundleID,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            guard AudioObjectGetPropertyData(object, &bundleAddress, 0, nil, &bundleSize, &bundleRef)
                == noErr, let bundleRef
            else { continue }
            let bundleID = bundleRef.takeUnretainedValue() as String
            if !bundleID.isEmpty, !result.contains(bundleID) {
                result.append(bundleID)
            }
        }
        return result
    }

    /// Имя приложения по bundle id для показа человеку.
    static func runningAppName(bundleID: String) -> String? {
        NSRunningApplication.runningApplications(withBundleIdentifier: bundleID)
            .first?
            .localizedName
    }
}
