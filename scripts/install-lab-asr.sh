#!/usr/bin/env bash
# Установка одного независимого локального распознавателя для Лаборатории.
set -euo pipefail
umask 077
here="$(cd "$(dirname "$0")/../tools/lab-asr" && pwd)"
root="${MEETINGRAFT_DATA_DIR:-$HOME/Library/Application Support/meetingraft}/lab-engines"
case "${1:-}" in
  tinyasr|tinyasr-windows)
    url=https://huggingface.co/TelegramMessenger/TinyASR/resolve/fd84d0d9d53869464859e521b7e783ddae89f056/models
    echo 'Устанавливается отдельная программа TinyASR с весами GPLv3.'
    ;;
  gigaam-v4) url=https://huggingface.co/ai-sage/GigaAM-v4/resolve/180301a192bb45bc2b2ca122e0d4aab24ffe7a96 ;;
  *) echo "Использование: $0 tinyasr|tinyasr-windows|gigaam-v4" >&2; exit 2 ;;
esac
mkdir -p "$root"
dest="$root/$1"
if [[ -e "$dest" || -L "$dest" ]]; then echo "Каталог уже существует: $dest" >&2; exit 1; fi
work=$(mktemp -d "$root/.install.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir "$work/engine"
cd "$work/engine"
if [[ "$1" == tinyasr-windows ]]; then
  base="$root/tinyasr"
  [[ -f "$base/protocol-v1" && ! -L "$base" ]] || { echo "Сначала установите tinyasr" >&2; exit 1; }
  ln "$base/model.tzf" "$base/vad.onnx" .
else
  while read -r hash file; do
    if [[ -n "${ASR_CACHE:-}" && -f "$ASR_CACHE/$file" ]]; then
      cp "$ASR_CACHE/$file" "$file"
    else
      curl -fsSL --retry 3 "$url/$file" -o "$file"
    fi
  done < "$here/$1.sha256"
  shasum -a 256 -c "$here/$1.sha256"
fi
if [[ "$1" == tinyasr* ]]; then
  rev=8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0
  src="$work/src"
  git init -q "$src"
  git -C "$src" remote add origin https://github.com/dkaraush/tinyasr.git
  git -C "$src" sparse-checkout init --cone
  git -C "$src" sparse-checkout set src
  git -C "$src" fetch --filter=blob:none --depth 1 origin "$rev"
  git -C "$src" checkout --detach "$rev"
  cp "$here/tinyasr_cli.rs" "$src/src/main.rs"
  CARGO_TARGET_DIR="$src/target" cargo build --manifest-path "$src/Cargo.toml" --offline --release
  cp "$src/target/release/tinyasr" "$src/LICENSE" "$src/LICENSE-EXCEPTION.md" .
  if [[ "$1" == tinyasr-windows ]]; then
    ./tinyasr --words </dev/null | grep -qx READY
    mv tinyasr "$base/tinyasr-words"
    echo "Поддержка окон установлена"
    exit 0
  fi
  ln tinyasr tinyasr-words
  gzip -dc en-ru-uk.tzf.gz >model.tzf
  gzip -dc silero_vad.onnx.gz >vad.onnx
  rm -- *.gz
  ./tinyasr --language ru </dev/null | grep -qx READY
else
  uv venv --python 3.12 --relocatable env
  uv pip install --python env/bin/python --only-binary=:all: -r "$here/requirements.txt"
  cp "$here/gigaam_v4.py" .
  env/bin/python -I -B gigaam_v4.py --language ru </dev/null | grep -qx READY
fi
echo 1 > protocol-v1
mv "$work/engine" "$dest"
echo "Установлено в $dest"
