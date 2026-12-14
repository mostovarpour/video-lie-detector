#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
for tool in node npm cargo ffmpeg ffprobe whisper-cli curl; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Missing $tool. See README.md for prerequisites." >&2
    exit 1
  fi
done
npm ci --no-fund --no-audit
mkdir -p .runtime/models
model=.runtime/models/ggml-base.en.bin
if [ -z "${VERITY_WHISPER_MODEL:-}" ] && [ ! -f "$model" ]; then
  curl --fail --location --retry 3 --output "$model.part" \
    https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin
  expected=a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002
  echo "$expected  $model.part" | shasum -a 256 -c -
  mv "$model.part" "$model"
fi
npm run build
cargo build --locked --release
echo 'Build complete. Run ./scripts/start.sh to start Verity.'
