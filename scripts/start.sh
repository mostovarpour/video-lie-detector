#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
if [ ! -f dist/index.html ] || [ ! -x target/release/verity ]; then
  if [ ! -d node_modules ]; then
    ./scripts/setup.sh
  else
    npm run build
    cargo build --locked --release
  fi
fi
exec ./target/release/verity
