# Source this before anything else: `. ./env.sh`. Every toolchain of this game
# lives under tools/ (scripts/fetch-tools.sh fills it), nothing outside this
# folder is written, and tools/ is not in git or the backup.
GAME_ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]:-$0}")" && pwd)
export RUSTUP_HOME="$GAME_ROOT/tools/rustup"
export CARGO_HOME="$GAME_ROOT/tools/cargo"
export JAVA_HOME="$GAME_ROOT/tools/android/jdk"
export ANDROID_HOME="$GAME_ROOT/tools/android/sdk"
export ANDROID_NDK_HOME="$GAME_ROOT/tools/android/ndk"
export TMPDIR="$GAME_ROOT/tools/tmp"
export PATH="$CARGO_HOME/bin:$JAVA_HOME/bin:$PATH"
# The LAN preview server; publishing needs WARPZONE_PUBLISH_TOKEN as well.
export WARPZONE_SERVER=${WARPZONE_SERVER:-http://192.168.178.10:2998}
mkdir -p "$TMPDIR"
