#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077
export MACOSX_DEPLOYMENT_TARGET=15.0
work=$(mktemp -d "${TMPDIR:-/tmp}/meetingraft-training.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export MODEL="${MODEL:-base}"
case "$MODEL" in base|small|large-v3-turbo) ;; *) exit 1 ;; esac
mkdir "$work/models"
ln -s "$HOME/Library/Application Support/meetingraft/models/ggml-$MODEL.bin" "$work/models/"
say -v Milena -r 165 -o "$work/train.aiff" 'Сегодня мы проверяем работу приложения. Обсудим план проекта и сроки запуска.'
say -v Milena -r 155 -o "$work/test.aiff" 'Завтра команда проверит эй пи ай проекта эр пи эр эйч.'
for part in train test; do
  ffmpeg -v error -i "$work/$part.aiff" -ar 16000 -ac 1 -f s16le "$work/$part.raw"
done
MEETINGRAFT_TRAINING_FIXTURE="$work" cargo test --locked "$@" training_fixture -- --ignored --nocapture
