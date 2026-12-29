#!/usr/bin/env bash
# Builds the app for testing and runs the named UI suites side by side: scripts/ui.sh edit-a edit-b
cd "$(dirname "$0")/.." && . scripts/env.sh
npm run build 2>&1 | grep -E "error" && exit 1
[ -f src-tauri/native/forms/pdfium.dll ] || bash scripts/get-xfa-engine.sh
mkdir -p "$CARGO_TARGET_DIR/quick/forms" && cp -u src-tauri/native/forms/pdfium.dll "$CARGO_TARGET_DIR/quick/forms/"
cargo build --profile quick -p offlinepdf --features tauri/custom-protocol 2>&1 | grep -E "^(error|warning)|Finished" -A12
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
export OFFLINEPDF_EXE="$(cygpath -m "$CARGO_TARGET_DIR")/quick/offlinepdf.exe"
mkdir -p ../.dev/tmp/logs
for s in "$@"; do node "tests/ui/$s.mjs" > "../.dev/tmp/logs/$s.log" 2>&1 & done
wait
for s in "$@"; do echo "== $s"; cat "../.dev/tmp/logs/$s.log"; done
