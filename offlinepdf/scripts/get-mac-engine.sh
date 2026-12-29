#!/usr/bin/env bash
# Fetches the PDF engine for Macs with Apple chips, checks it against a fixed checksum and puts it where the build expects it.
set -euo pipefail
cd "$(dirname "$0")/.."
sum=ff40366e606f1e8fc60a1bc263794f386ec6ce0c891f714d87f2e7c38e324110
[ -s src-tauri/native/libpdfium.dylib ] && exit 0
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 -o "$tmp/pdfium.tgz" https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8230/pdfium-mac-arm64.tgz
echo "$sum  $tmp/pdfium.tgz" | shasum -a 256 -c -
tar -xzf "$tmp/pdfium.tgz" -C "$tmp" lib/libpdfium.dylib
python3 scripts/check-engine.py "$tmp/lib/libpdfium.dylib"
mkdir -p src-tauri/native && mv "$tmp/lib/libpdfium.dylib" src-tauri/native/
