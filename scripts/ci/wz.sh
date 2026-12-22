#!/bin/bash
# Build the `wz` CLI for one target into dist/wz-<version>-<target>[.exe]:
#     scripts/ci/wz.sh <target>
#   x86_64-unknown-linux-musl, aarch64-unknown-linux-musl   static (Linux, zig)
#   x86_64-pc-windows-gnu                                   wz.exe (Linux, zig)
#   universal-apple-darwin                                  arm64 + x86_64 (macOS)
# The default server comes from WARPZONE_DEFAULT_SERVER at build time.
set -euo pipefail
cd "$(dirname "$0")/../.."
t=${1:?usage: scripts/ci/wz.sh <target>}
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
T=${CARGO_TARGET_DIR:-target}
mkdir -p dist
case $t in
    *-linux-musl)
        rustup target add "$t" >/dev/null
        cargo zigbuild --locked --release --target "$t" -p warpzone-cli
        cp "$T/$t/release/wz" "dist/wz-$V-$t" ;;
    x86_64-pc-windows-gnu)
        rustup target add "$t" >/dev/null
        cargo zigbuild --locked --release --target "$t" -p warpzone-cli
        cp "$T/$t/release/wz.exe" "dist/wz-$V-$t.exe" ;;
    universal-apple-darwin)
        for a in aarch64-apple-darwin x86_64-apple-darwin; do
            rustup target add "$a" >/dev/null
            MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --locked --release --target "$a" -p warpzone-cli
        done
        lipo -create -output "dist/wz-$V-$t" "$T/aarch64-apple-darwin/release/wz" "$T/x86_64-apple-darwin/release/wz"
        codesign --force --sign - "dist/wz-$V-$t" ;;
    *) echo "unknown target $t" >&2; exit 1 ;;
esac
ls -l dist
