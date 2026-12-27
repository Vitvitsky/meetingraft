#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=15.0
core="$PWD/target/native"
app="$PWD/target/debug/bundle/macos/MeetingRaft Desktop.app"
bin="$app/Contents/MacOS"
src="$PWD/../macos/Sources"
mkdir -p "$core/bindings"
(cd ../../rust && CARGO_TARGET_DIR="$core" cargo build --locked -p meetingraft-ffi --features whisper -p uniffi-bindgen)
lib="$core/debug/libmeetingraft_ffi.dylib"
(cd ../../rust && "$core/debug/uniffi-bindgen" generate --library "$lib" --language swift --out-dir "$core/bindings" --metadata-no-deps --no-format)
if [[ ${1:-} == core ]]; then exit; fi
extra=()
if [[ ${1:-} == test ]]; then
  bin="$PWD/target/check"
  mkdir -p "$bin"
  extra=(-D CONTROL Control.swift)
fi
swiftc -swift-version 6 -Xcc -fmodule-map-file="$core/bindings/meetingraft_ffiFFI.modulemap" \
 "$core/bindings/meetingraft_ffi.swift" "$src"/Audio/{Audio*,CaptureReadiness,CaptureStartTiming,HostClock,MicrophoneCapture,PCMDownmixer,SystemAudioCapture}.swift \
 "$src/Meetings/MeetingTitle.swift" Capture.swift ${extra[@]+"${extra[@]}"} "$lib" -o "$bin/capture"
cp "$lib" "$bin/"
install_name_tool -change "$(otool -D "$lib" | tail -1)" @executable_path/libmeetingraft_ffi.dylib "$bin/capture"
codesign -fs - "$bin/libmeetingraft_ffi.dylib"
codesign -fs - "$bin/capture"
if [[ ${1:-} != test ]]; then
  codesign -fs - "$app"
  codesign --verify --deep --strict "$app"
fi
