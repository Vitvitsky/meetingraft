#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077
export MACOSX_DEPLOYMENT_TARGET=15.0
work=$(mktemp -d "${TMPDIR:-/tmp}/meetingraft-lab.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
models="$HOME/Library/Application Support/meetingraft/models"
mkdir "$work/models"
for name in ggml-base.bin ggml-small.bin ggml-large-v3-turbo.bin gigaam; do
  if [[ -e "$models/$name" ]]; then ln -s "$models/$name" "$work/models/$name"; fi
done
if [[ -d "$models/../lab-engines" ]]; then
  cp -cR "$models/../lab-engines" "$work/lab-engines"
fi
say -v Milena -r 165 -o "$work/speech.aiff" 'Сегодня мы проверяем работу приложения. Обсудим план проекта и сроки запуска.'
ffmpeg -v error -i "$work/speech.aiff" -ar 16000 -ac 1 -f s16le "$work/speech.raw"
MEETINGRAFT_LAB_FIXTURE="$work" cargo test --locked "$@" lab_fixture -- --ignored --nocapture
