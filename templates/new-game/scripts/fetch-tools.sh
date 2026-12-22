#!/bin/bash
# Put every toolchain this game needs under tools/: Rust (the version in
# rust-toolchain.toml, with the Android targets), a JDK 17, Android build-tools
# and platform 35, and the NDK (the Rust game on Android needs its linker and
# libraries). Nothing is installed anywhere else. Run once; running it again
# only adds what is missing. Downloads the platform's checkout already has are
# taken from there.
set -euo pipefail
ROOT=$(cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
. ./env.sh
A=tools/android
D=$A/downloads
mkdir -p "$D"
SHARED=$ROOT/../warpzone/.toolchain/android/downloads

if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
    curl -sSf https://sh.rustup.rs -o tools/rustup-init.sh
    sh tools/rustup-init.sh -y --no-modify-path --profile minimal --default-toolchain none
fi
rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install

get() { # url file hash-tool hash
    local z=$D/$2
    if [ -f "$z" ] && echo "$4  $z" | "$3" -c --status; then return; fi
    if [ -f "$SHARED/$2" ] && echo "$4  $SHARED/$2" | "$3" -c --status; then
        cp "$SHARED/$2" "$z"
        return
    fi
    echo "downloading $2"
    curl -sSfL --retry 3 -o "$z.part" "$1"
    echo "$4  $z.part" | "$3" -c --status || { echo "checksum mismatch: $2" >&2; rm -f "$z.part"; exit 1; }
    mv "$z.part" "$z"
}

JDK=OpenJDK17U-jdk_x64_linux_hotspot_17.0.20.1_1.tar.gz
NDK=android-ndk-r27c
if [ ! -x "$A/jdk/bin/javac" ]; then
    get "https://github.com/adoptium/temurin17-binaries/releases/download/jdk-17.0.20.1%2B1/$JDK" "$JDK" sha256sum \
        3808d1d15e3ec6bd5b84057fb5d84c33d8a1536a258146bcea2e603fc726e08e
    rm -rf "$A/jdk" && mkdir -p "$A/jdk"
    tar -xzf "$D/$JDK" -C "$A/jdk" --strip-components=1
fi
if [ ! -x "$A/sdk/build-tools/35.0.0/aapt2" ]; then
    get https://dl.google.com/android/repository/build-tools_r35_linux.zip build-tools_r35_linux.zip sha1sum \
        2cfaa0bbb2336e9ec18ed3ecea84fa2e2af607bc
    rm -rf "$A/sdk/build-tools" && mkdir -p "$A/sdk/build-tools"
    unzip -q "$D/build-tools_r35_linux.zip" -d "$A/sdk/build-tools"
    mv "$A/sdk/build-tools/android-15" "$A/sdk/build-tools/35.0.0"
fi
if [ ! -f "$A/sdk/platforms/android-35/android.jar" ]; then
    get https://dl.google.com/android/repository/platform-35_r02.zip platform-35_r02.zip sha1sum \
        0bb560a90a7a2cbd0dd8348224d518b638fe7949
    rm -rf "$A/sdk/platforms" && mkdir -p "$A/sdk/platforms"
    unzip -q "$D/platform-35_r02.zip" -d "$A/sdk/platforms"
    mv "$A/sdk/platforms/android-35"* "$A/sdk/platforms/android-35" 2>/dev/null || true
fi
if [ ! -x "$A/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/clang" ]; then
    get "https://dl.google.com/android/repository/$NDK-linux.zip" "$NDK-linux.zip" sha1sum \
        090e8083a715fdb1a3e402d0763c388abb03fb4e
    rm -rf "$A/ndk" "${A:?}/$NDK"
    unzip -q "$D/$NDK-linux.zip" "$NDK/toolchains/llvm/prebuilt/linux-x86_64/*" "$NDK/source.properties" -d "$A"
    mv "$A/$NDK" "$A/ndk"
    # 664 MB that are not needed twice.
    rm -f "$D/$NDK-linux.zip"
fi
echo "tools ready: $(rustc --version), $("$A/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/clang" --version | head -1)"
