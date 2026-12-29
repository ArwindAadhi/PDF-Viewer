#!/usr/bin/env bash
# Starts the built Mac app with its own data folder, opens real PDFs in it, and checks that they open and get drawn.
# usage: tests/mac-launch.sh OfflinePDF.app folder-with-pdfs     (13_embedded_fonts.pdf is opened the way Finder does it)
set -uo pipefail
app=$(cd "$1" && pwd); data=$(mktemp -d); shots=mac-shots; mkdir -p $shots; bad=0
cp "$2"/*.pdf "$data/"
late="$data/13_embedded_fonts.pdf"
pass() { echo "PASS $*"; }
fail() { echo "FAIL $*"; bad=1; }
ask() { sqlite3 -readonly "$1" "$2" 2>/dev/null; }
db="$data/data/library.db"
opened="select count(*) from documents where opened is not null and pages > 0"
codesign --verify --deep "$app" && pass "the signature of the package is intact" || fail "the signature of the package"
files=(); for f in "$data"/*.pdf; do [ "$f" = "$late" ] || files+=("$f"); done
OFFLINEPDF_TRACE=1 OFFLINEPDF_DATA="$data/data" "$app/Contents/MacOS/offlinepdf" "${files[@]}" > "$data/log.txt" 2>&1 & pid=$!
trap 'kill $pid 2>/dev/null' EXIT
n=0
for _ in $(seq 1 80); do
  sleep 0.5; kill -0 $pid 2>/dev/null || break
  n=$(ask "$db" "$opened"); [ "${n:-0}" -ge ${#files[@]} ] && break
done
[ "${n:-0}" = ${#files[@]} ] && pass "opened $n of ${#files[@]} PDFs" || fail "opened ${n:-0} of ${#files[@]} PDFs"
ask "$db" "select '     ' || name || ', pages: ' || pages from documents order by name"
sleep 4; screencapture -x $shots/started.png || echo "no screenshot possible"
drawn() { grep -E "^answer 200 /page/" "$data/log.txt" | awk '$4 > 100000' | wc -l | tr -d ' '; }
t=$(drawn); [ "$t" -gt 0 ] && pass "the engine drew $t page pictures for the interface" || fail "no page was drawn for the interface"
# Finder hands files over with an Apple event, not on the command line.
open -a "$app" "$late"; own="$HOME/Library/Application Support/com.offlinepdf.desktop/library.db"
q="select pages from documents where name = '$(basename "$late")' and opened is not null"; p=
for _ in $(seq 1 40); do
  sleep 0.5; p=$(ask "$db" "$q"); [ -n "$p" ] && { pass "Finder's way, app running: $p pages"; break; }
  p=$(ask "$own" "$q"); [ -n "$p" ] && { pass "Finder's way, app started by it: $p pages"; break; }
done
[ -n "$p" ] || fail "opening a file the way Finder does"
sleep 3; screencapture -x $shots/finder.png || true
kill -0 $pid 2>/dev/null && pass "still running at the end" || fail "the app ended"
echo "--- output of the app"; sort "$data/log.txt" | head -40
[ $bad = 0 ] || ls -lR "$data" | head -60
exit $bad
