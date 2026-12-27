#!/bin/bash
# Builds dist/warpzone-launcher-<version>-android.apk: the Android launcher
# (android/), plain Java with no libraries, no Gradle — aapt2, javac, d8,
# zipalign and apksigner. Toolchain: tools/fetch-android.sh (into
# .toolchain/android), or $JAVA_HOME and $ANDROID_HOME when they are set.
#
# Signing (Android only updates an app with the same key):
#   WZ_ANDROID_KEYSTORE=<file.jks> WZ_ANDROID_KS_PASS=<password>   the release key
#     (alias "warpzone"; CI writes it from secrets; a local copy lives in
#     .toolchain/android/release/, never in git).
#   otherwise: a throwaway debug key, and the file is named ...-debugkey.apk.
# The version is the workspace's (Cargo.toml); versionCode = major*1000000 +
# minor*1000 + patch, so it grows with every release.
#
# A LAN preview for a server on a private network:
#   WZ_LAN_SERVER=http://<ip>[:port]   that server is the default, it may hand
#     out the launcher's own updates, and it is the only address plain HTTP is
#     allowed to. The file lands in dist/lan/. Every other build allows no such
#     thing, and the release key never signs one of these.
#
# Another application id (WZ_ANDROID_APP_ID=<id>): the app installs under that
# id instead of gg.warpzone.launcher and also takes the switch intent
# <id>.WARP, for an instance whose launchers were installed under another id.
set -euo pipefail
ROOT=$(cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
T=$ROOT/.toolchain/android
JAVA_HOME=${JAVA_HOME:-$T/jdk}
[ -x "$JAVA_HOME/bin/javac" ] || JAVA_HOME=$T/jdk
SDK=${ANDROID_HOME:-$T/sdk}
[ -f "$SDK/platforms/android-35/android.jar" ] || SDK=$T/sdk
BT=$SDK/build-tools/35.0.0
JAR=$SDK/platforms/android-35/android.jar
[ -x "$BT/aapt2" ] && [ -f "$JAR" ] || { echo "no Android toolchain: run tools/fetch-android.sh" >&2; exit 1; }
export JAVA_HOME PATH="$JAVA_HOME/bin:$PATH"

V=${WZ_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
IFS=. read -r MA MI PA <<<"${V%%-*}"
CODE=$((MA * 1000000 + MI * 1000 + PA))
if [ -n "${WZ_ANDROID_KEYSTORE:-}" ]; then
    KS=$WZ_ANDROID_KEYSTORE SUFFIX=
    : "${WZ_ANDROID_KS_PASS:?WZ_ANDROID_KS_PASS is needed with WZ_ANDROID_KEYSTORE}"
else
    KS=$T/debug.jks SUFFIX=-debugkey
    export WZ_ANDROID_KS_PASS=android
    [ -f "$KS" ] || keytool -genkeypair -keystore "$KS" -storepass android -keypass android -alias warpzone \
        -keyalg EC -groupname secp256r1 -validity 10000 -dname "CN=Warpzone debug" >/dev/null 2>&1
    echo "note: signing with the debug key" >&2
fi

B=$ROOT/build/android
rm -rf "$B" && mkdir -p "$B/classes" "$B/dex" "$B/gen" "$ROOT/dist"
RES=android/res
SERVER=https://warpzone.gg OWN_SERVER=false DIST=$ROOT/dist
# A private instance over HTTPS (WZ_PRIVATE_SERVER): its URL, which may
# carry an access path, is the default and hands out the launcher's own updates.
if [ -n "${WZ_PRIVATE_SERVER:-}" ]; then
    [[ $WZ_PRIVATE_SERVER =~ ^https://[A-Za-z0-9.-]+(/[A-Za-z0-9/_-]*)?$ ]] ||
        { echo "WZ_PRIVATE_SERVER must be an https:// URL" >&2; exit 1; }
    SERVER=${WZ_PRIVATE_SERVER%/} OWN_SERVER=true DIST=${WZ_DIST_DIR:-$ROOT/dist/private}
    mkdir -p "$DIST"
elif [ -n "${WZ_LAN_SERVER:-}" ]; then
    [[ $WZ_LAN_SERVER =~ ^http://([0-9]{1,3}(\.[0-9]{1,3}){3})(:[0-9]{1,5})?$ ]] ||
        { echo "WZ_LAN_SERVER must be http://<ip>[:port]" >&2; exit 1; }
    host=${BASH_REMATCH[1]}
    [ "$(basename "$KS")" != warpzone-release.jks ] || { echo "the release key does not sign a LAN build" >&2; exit 1; }
    SERVER=$WZ_LAN_SERVER OWN_SERVER=true DIST=$ROOT/dist/lan
    mkdir -p "$DIST"
    cp -r android/res "$B/res"
    RES=$B/res
    cat > "$RES/xml/network_security_config.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<!-- LAN preview build: plain HTTP to this one address and nothing else. -->
<network-security-config>
    <base-config cleartextTrafficPermitted="false" />
    <domain-config cleartextTrafficPermitted="true">
        <domain includeSubdomains="false">$host</domain>
    </domain-config>
</network-security-config>
XML
fi
cat > "$B/gen/BuildConfig.java" <<JAVA
package gg.warpzone.launcher;

/** Written by android/build.sh. */
final class BuildConfig {
    private BuildConfig() {
    }

    static final String DEFAULT_SERVER = "$SERVER";
    /** A LAN preview: its server may hand out the launcher's own updates. */
    static final boolean OWN_SERVER = $OWN_SERVER;
}
JAVA
MANIFEST=android/AndroidManifest.xml RENAME=()
if [ -n "${WZ_ANDROID_APP_ID:-}" ]; then
    [[ $WZ_ANDROID_APP_ID =~ ^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$ ]] || { echo "WZ_ANDROID_APP_ID is not an application id" >&2; exit 1; }
    MANIFEST=$B/AndroidManifest.xml RENAME=(--rename-manifest-package "$WZ_ANDROID_APP_ID")
    # Only the activity's intent filters: an <intent> under <queries> takes one
    # action at most, and Android refuses the whole APK otherwise (0.3.97).
    sed "/<application/,\$ s|^\( *\)<action android:name=\"gg.warpzone.launcher.WARP\" />|&\n\1<action android:name=\"$WZ_ANDROID_APP_ID.WARP\" />|" android/AndroidManifest.xml >"$MANIFEST"
    grep -q "\"$WZ_ANDROID_APP_ID.WARP\"" "$MANIFEST" || { echo "android/build.sh: no switch intent in the manifest" >&2; exit 1; }
    ! sed -n '/<queries>/,/<\/queries>/p' "$MANIFEST" | grep -q "\"$WZ_ANDROID_APP_ID.WARP\"" || { echo "android/build.sh: the switch intent ended up in <queries>" >&2; exit 1; }
fi
# The launcher's own words in six languages (android/assets/i18n, 2026-12-06): complete, or no build.
python3 android/i18n-check.py
"$BT/aapt2" compile --dir "$RES" -o "$B/res.zip"
"$BT/aapt2" link -o "$B/unsigned.apk" -I "$JAR" --manifest "$MANIFEST" "${RENAME[@]}" \
    --min-sdk-version 26 --target-sdk-version 34 --version-code "$CODE" --version-name "$V" -A android/assets "$B/res.zip"
find android/src "$B/gen" -name '*.java' > "$B/sources.txt"
javac -source 8 -target 8 -bootclasspath "$JAR:$BT/core-lambda-stubs.jar" -Xlint:-options -encoding UTF-8 -d "$B/classes" @"$B/sources.txt"
"$BT/d8" --release --min-api 26 --lib "$JAR" --output "$B/dex" $(find "$B/classes" -name '*.class')
cp LICENSE "$B/dex/"
(cd "$B/dex" && jar -u -M -f "$B/unsigned.apk" classes.dex LICENSE)
"$BT/zipalign" -p -f 4 "$B/unsigned.apk" "$B/aligned.apk"
OUT=$DIST/warpzone-launcher-$V-android$SUFFIX.apk
"$BT/apksigner" sign --ks "$KS" --ks-pass env:WZ_ANDROID_KS_PASS --ks-key-alias warpzone --out "$OUT" "$B/aligned.apk"
"$BT/apksigner" verify "$OUT"
echo "$OUT ($(du -k "$OUT" | cut -f1) KB, versionName $V, versionCode $CODE)"
