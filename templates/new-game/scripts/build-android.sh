#!/bin/bash
# build/dist/__GAME_KEY__-<version>-android.apk: the crate as libgame.so and the
# small activity in android/, without Gradle: aapt2, javac, d8, zipalign and
# apksigner, as in the platform's android/build.sh.
#
# Signed with secrets/android-debug.jks, made once and kept: Android only
# updates an app with the same key, so an APK must install over the one before.
# versionCode = major*1000000 + minor*1000 + patch: it grows with the version.
# ANDROID_ABIS="arm64-v8a x86_64" adds the emulator's. The default is phones.
set -euo pipefail
cd "$(dirname "$0")/.."
. ./env.sh
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r MA MI PA <<<"${V%%-*}"
CODE=$((MA * 1000000 + MI * 1000 + PA))
BT=$ANDROID_HOME/build-tools/35.0.0
JAR=$ANDROID_HOME/platforms/android-35/android.jar
NDK=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
MIN_SDK=26
[ -x "$BT/aapt2" ] && [ -f "$JAR" ] && [ -x "$NDK/clang" ] || { echo "no Android tools: run scripts/fetch-tools.sh" >&2; exit 1; }

B=build/android
OUT=build/dist/__GAME_KEY__-$V-android.apk
rm -rf "$B" && mkdir -p "$B/classes" "$B/apk" build/dist

for abi in ${ANDROID_ABIS:-arm64-v8a}; do
    case $abi in
        arm64-v8a) rust=aarch64-linux-android ;;
        x86_64) rust=x86_64-linux-android ;;
        *) echo "unknown ABI $abi" >&2; exit 1 ;;
    esac
    up=${rust//-/_}
    export "CC_$up=$NDK/$rust$MIN_SDK-clang" "AR_$up=$NDK/llvm-ar"
    export "CARGO_TARGET_${up^^}_LINKER=$NDK/$rust$MIN_SDK-clang"
    cargo build --release --target "$rust" --lib
    mkdir -p "$B/apk/lib/$abi"
    cp "target/$rust/release/libgame.so" "$B/apk/lib/$abi/"
done

"$BT/aapt2" compile --dir android/res -o "$B/res.zip"
"$BT/aapt2" link -o "$B/unsigned.apk" -I "$JAR" --manifest android/AndroidManifest.xml \
    --min-sdk-version "$MIN_SDK" --target-sdk-version 34 --version-code "$CODE" --version-name "$V" "$B/res.zip"
find android/src -name '*.java' > "$B/sources.txt"
javac -source 8 -target 8 -bootclasspath "$JAR" -Xlint:-options -encoding UTF-8 -d "$B/classes" @"$B/sources.txt"
"$BT/d8" --release --min-api "$MIN_SDK" --lib "$JAR" --output "$B/apk" $(find "$B/classes" -name '*.class')
cp LICENSE-MIT LICENSE-APACHE "$B/apk/"
(cd "$B/apk" && jar -u -M -f ../unsigned.apk classes.dex LICENSE-MIT LICENSE-APACHE lib)
"$BT/zipalign" -p -f 4 "$B/unsigned.apk" "$B/aligned.apk"

KS=secrets/android-debug.jks
if [ ! -f "$KS" ]; then
    (umask 077 && mkdir -p secrets && keytool -genkeypair -keystore "$KS" -storepass android -keypass android -alias game \
        -keyalg EC -groupname secp256r1 -validity 10000 -dname "CN=__GAME_KEY__ preview" >/dev/null 2>&1)
fi
WZ_KS_PASS=android "$BT/apksigner" sign --ks "$KS" --ks-pass env:WZ_KS_PASS --ks-key-alias game --out "$OUT" "$B/aligned.apk"
rm -f "$OUT.idsig"
"$BT/apksigner" verify "$OUT"
"$BT/aapt2" dump badging "$OUT" | grep -q "package: name='__ANDROID_PACKAGE__' versionCode='$CODE'" || { echo "$OUT: not the package it should be" >&2; exit 1; }
echo "$OUT"
