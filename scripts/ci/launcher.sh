#!/bin/bash
# Build the launcher for one platform into dist/:
#     scripts/ci/launcher.sh linux     warpzone-launcher-<v>-linux-x86_64.tar.gz    (Linux)
#     scripts/ci/launcher.sh windows   warpzone-launcher-<v>-windows-x86_64.zip     (Linux, zig)
#     scripts/ci/launcher.sh macos     warpzone-launcher-<v>-macos-universal.tar.gz (macOS:
#                                      Warpzone.app, arm64 + x86_64, ad-hoc signed)
#     scripts/ci/launcher.sh android   warpzone-launcher-<v>-android.apk            (android/build.sh,
#                                      key from WZ_ANDROID_KEYSTORE / WZ_ANDROID_KS_PASS)
# The default server is WARPZONE_DEFAULT_SERVER (https://warpzone.gg if unset); it
# also hands out the launcher's own updates.
set -euo pipefail
cd "$(dirname "$0")/../.."
p=${1:?usage: scripts/ci/launcher.sh linux|windows|macos|android}
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
T=${CARGO_TARGET_DIR:-target}
export WARPZONE_DEFAULT_SERVER=${WARPZONE_DEFAULT_SERVER:-https://warpzone.gg}
out=dist
mkdir -p "$out"
case $p in
    linux)
        cargo build --locked --release -p warpzone-launcher
        d=warpzone-launcher-$V-linux-x86_64
        rm -rf "${out:?}/$d" && mkdir -p "$out/$d"
        cp "$T/release/warpzone" packaging/linux/warpzone.desktop LICENSE-MIT LICENSE-APACHE assets/fonts/*-OFL.txt "$out/$d/"
        tar -C "$out" -czf "$out/$d.tar.gz" "$d"
        rm -rf "${out:?}/$d" ;;
    windows)
        rustup target add x86_64-pc-windows-gnu >/dev/null
        cargo zigbuild --locked --release --target x86_64-pc-windows-gnu -p warpzone-launcher
        d=warpzone-launcher-$V-windows-x86_64
        rm -rf "${out:?}/$d" "$out/$d.zip" && mkdir -p "$out/$d"
        cp "$T/x86_64-pc-windows-gnu/release/warpzone.exe" LICENSE-MIT LICENSE-APACHE assets/fonts/*-OFL.txt "$out/$d/"
        (cd "$out" && python3 -m zipfile -c "$d.zip" "$d")
        rm -rf "${out:?}/$d" ;;
    macos)
        for t in aarch64-apple-darwin x86_64-apple-darwin; do
            rustup target add "$t" >/dev/null
            MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --locked --release --target "$t" -p warpzone-launcher
        done
        d=warpzone-launcher-$V-macos-universal
        rm -rf "${out:?}/$d" && mkdir -p "$out/$d"
        lipo -create -output "$out/$d/warpzone" \
            "$T/aarch64-apple-darwin/release/warpzone" "$T/x86_64-apple-darwin/release/warpzone"
        # Warpzone.app with its icon, ad-hoc signed (codesign -s -): not notarised.
        bash packaging/macos/build-app.sh "$out/$d/warpzone" "$V" "$out/$d"
        rm "$out/$d/warpzone"
        codesign --verify --deep "$out/$d/Warpzone.app"
        cp LICENSE-MIT LICENSE-APACHE "$out/$d/"
        tar -C "$out" -czf "$out/$d.tar.gz" "$d"
        rm -rf "${out:?}/$d" ;;
    android)
        : "${WZ_ANDROID_KEYSTORE:?the release key (WZ_ANDROID_KEYSTORE, WZ_ANDROID_KS_PASS)}"
        WZ_PRIVATE_SERVER=$WARPZONE_DEFAULT_SERVER WZ_DIST_DIR=$PWD/$out bash android/build.sh
        rm -f "$out"/*.idsig ;;
    *) echo "unknown platform $p" >&2; exit 1 ;;
esac
ls -l "$out"
