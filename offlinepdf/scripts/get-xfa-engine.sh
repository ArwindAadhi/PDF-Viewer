#!/usr/bin/env bash
# Fetches the PDFium build with XFA and V8 that only XFA forms use (33 MB, so it is not kept in git).
cd "$(dirname "$0")/.." && set -e
sum=f84314f2dfd8bd25bdf7a1ce52a58728baf392526088b214a285adee386a19a0
to=../.dev/engines/pdfium-v8; mkdir -p "$to" src-tauri/native/forms
[ -f "$to/bin/pdfium.dll" ] || {
  curl -fsSL -o "$to/engine.tgz" https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/8230/pdfium-v8-win-x64.tgz
  echo "$sum  $to/engine.tgz" | sha256sum -c && tar xzf "$to/engine.tgz" -C "$to"
}
cp "$to/bin/pdfium.dll" src-tauri/native/forms/pdfium.dll
