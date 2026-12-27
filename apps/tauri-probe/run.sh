#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
case "${1:-}" in
  fixture|silent) ;;
  devices) echo '12 секунд микрофона и системного звука с тестовой фразой. Не запускайте во время звонка.' ;;
  *) echo 'Использование: ./run.sh fixture | silent | devices' >&2; exit 2 ;;
esac
umask 077
model="$HOME/Library/Application Support/meetingraft/models/ggml-base.bin"
[[ -s "$model" ]] || { echo 'Сначала установите Whisper base в MeetingRaft.' >&2; exit 2; }
work="$(mktemp -d "${TMPDIR:-/tmp}/meetingraft-probe.XXXXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/models"
ln -s "$model" "$work/models/ggml-base.bin"
say -v Milena -r 165 -o "$work/speech.aiff" 'Сегодня мы проверяем работу приложения. Обсудим план проекта и сроки запуска.'
ffmpeg -v error -i "$work/speech.aiff" -ar 16000 -ac 1 -f f32le "$work/speech.raw"
"target/MeetingRaft Probe.app/Contents/MacOS/meetingraft-probe" "$1" "$work"
