#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077
export MACOSX_DEPLOYMENT_TARGET=15.0
bash capture.sh test
work=$(mktemp -d "${TMPDIR:-/tmp}/meetingraft-check.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
model="$HOME/Library/Application Support/meetingraft/models/ggml-base.bin"
[[ -s "$model" ]] || { echo 'Для проверки нужен Whisper base.' >&2; exit 2; }
say -v Milena -r 165 -o "$work/speech.aiff" 'Сегодня мы проверяем работу приложения. Обсудим план проекта и сроки запуска.'
for mode in missing both; do
  mkdir -p "$work/$mode/models"
  ln -s "$model" "$work/$mode/models/ggml-base.bin"
  ffmpeg -v error -i "$work/speech.aiff" -ar 16000 -ac 1 -f f32le "$work/$mode/speech.raw"
done
touch "$work/missing/missing"
MEETINGRAFT_FIXTURE="$work" cargo test --locked control_tracks -- --ignored --nocapture 2>"$work/decoder.log" || {
  tail -20 "$work/decoder.log" >&2
  exit 1
}
if grep -Eq 'whisper_full_with_state:.*token[[:space:]]*=' "$work/decoder.log"; then
  echo 'В диагностике обнаружен вывод токенов Whisper' >&2
  exit 1
fi
