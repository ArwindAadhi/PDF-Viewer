#!/usr/bin/env bash
# Builds the Android app for 64-bit ARM phones and puts the signed APK into release/. Run scripts/android-key.sh once before.
cd "$(dirname "$0")/.." && . scripts/android-env.sh
set -o pipefail
lib=src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a
mkdir -p "$lib" && cp -u ../.dev/android/pdfium/lib/libpdfium.so "$lib/" || exit 1
python scripts/check-engine.py "$lib/libpdfium.so" || exit 1
key="$(cygpath -m "$ROOT")/.dev/android/key/offlinepdf.jks"
[ -f "$key" ] && export OFFLINEPDF_KEYSTORE="$key"
npm run build || exit 1
npx tauri android build --apk --target aarch64 --ci || exit 1
