#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=15.0
root="$PWD"
core="$root/target/core"
app="$root/target/MeetingRaft Probe.app/Contents"
bin="$app/MacOS"
src="$root/../macos/Sources"
mkdir -p "$bin" "$core/generated"
(cd ../../rust && CARGO_TARGET_DIR="$core" cargo build --locked -p meetingraft-ffi --features whisper -p uniffi-bindgen)
lib="$core/debug/libmeetingraft_ffi.dylib"
(cd ../../rust && "$core/debug/uniffi-bindgen" generate --library "$lib" --language swift --out-dir "$core/generated" --metadata-no-deps --no-format)
swiftc -swift-version 6 -Xcc -fmodule-map-file="$core/generated/meetingraft_ffiFFI.modulemap" \
  "$core/generated/meetingraft_ffi.swift" "$src"/Audio/{Audio*,CaptureReadiness,CaptureStartTiming,HostClock,MicrophoneCapture,PCMDownmixer,SystemAudioCapture}.swift \
  "$src/Meetings/MeetingTitle.swift" Probe.swift "$lib" -o "$bin/capture"
cp "$lib" "$bin/"
install_name_tool -change "$(otool -D "$lib" | tail -1)" @executable_path/libmeetingraft_ffi.dylib "$bin/capture"
cargo build --locked
cp target/debug/meetingraft-probe "$bin/"
cp Info.plist "$app/"
for f in libmeetingraft_ffi.dylib capture meetingraft-probe; do
  codesign -fs - "$bin/$f"
done
codesign -fs - "$app/.."
