#!/usr/bin/env bash
# Starts the built Mac app with its own data folder and a PDF, and checks that it runs, opens the file and draws it.
# usage: tests/mac-launch.sh OfflinePDF.app some.pdf
set -euo pipefail
app=$1; data=$(mktemp -d); file="$data/test.pdf"; cp "$2" "$file"
codesign --verify --deep "$app"
OFFLINEPDF_DATA="$data/data" "$app/Contents/MacOS/offlinepdf" "$file" > "$data/log.txt" 2>&1 & pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT
for i in $(seq 1 60); do
  sleep 0.5
  kill -0 $pid || { echo "The app ended."; cat "$data/log.txt"; exit 1; }
  # The library notes an open document with its number of pages once the interface has shown it.
  n=$(sqlite3 -readonly "$data/data/library.db" "select pages from documents where opened is not null and pages > 0" 2>/dev/null || true)
  [ -n "$n" ] && { sleep 3; screencapture -x mac-launch.png || true; kill -0 $pid; echo "PASS opened a file with $n pages after $((i / 2)) s"; exit 0; }
done
echo "FAIL the file was not opened"; cat "$data/log.txt"; screencapture -x mac-launch.png || true
sqlite3 -readonly "$data/data/library.db" "select name, pages, opened from documents" || true; ls -lR "$data" | head -40; exit 1
