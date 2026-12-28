# Source this in Git Bash. Keeps caches, builds and temp files on D: for this shell only.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -W | tr '/' '\\')"
export CARGO_HOME="$ROOT\\.dev\\cargo" CARGO_TARGET_DIR="$ROOT\\.dev\\target"
export npm_config_cache="$ROOT\\.dev\\npm-cache" TMP="$ROOT\\.dev\\tmp" TEMP="$ROOT\\.dev\\tmp"
export PDFIUM_DLL="$ROOT\\offlinepdf\\src-tauri\\native\\pdfium.dll"
# Same author as the repository's first commit; set here because Git has no identity on this PC.
export GIT_AUTHOR_NAME=ArwindAadhi GIT_AUTHOR_EMAIL=ArwindAadhi@users.noreply.github.com
export GIT_COMMITTER_NAME="$GIT_AUTHOR_NAME" GIT_COMMITTER_EMAIL="$GIT_AUTHOR_EMAIL"
