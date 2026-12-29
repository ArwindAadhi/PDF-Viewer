# Source this in Git Bash to build for Android. The Android SDK of this PC is used as it is; everything else stays on D:.
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"
export RUSTUP_HOME="$ROOT\\.dev\\rustup" CARGO_TARGET_DIR="$ROOT\\.dev\\target-android"
export ANDROID_HOME="${ANDROID_HOME:-$LOCALAPPDATA\\Android\\Sdk}" NDK_HOME="$ROOT\\.dev\\android\\android-ndk-r28c"
export JAVA_HOME="${JAVA_HOME:-C:\\Program Files\\Java\\jdk-17}" GRADLE_USER_HOME="$ROOT\\.dev\\gradle"
# For plain cargo commands; the Tauri command line sets the same for its own builds.
NB="$(cygpath -m "$NDK_HOME")/toolchains/llvm/prebuilt/windows-x86_64/bin"
export CC_aarch64_linux_android="$NB/aarch64-linux-android24-clang.cmd" CXX_aarch64_linux_android="$NB/aarch64-linux-android24-clang++.cmd"
export AR_aarch64_linux_android="$NB/llvm-ar.exe" CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NB/aarch64-linux-android24-clang.cmd"
