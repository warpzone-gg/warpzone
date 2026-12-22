#!/bin/bash
# Build warpzone-server, static, into dist/warpzone-server-<version>-<arch>-linux-musl
# (the name deploy/Dockerfile.release downloads):
#     scripts/ci/server.sh x86_64|aarch64          (Linux, zig)
set -euo pipefail
cd "$(dirname "$0")/../.."
a=${1:?usage: scripts/ci/server.sh x86_64|aarch64}
t=$a-unknown-linux-musl
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
T=${CARGO_TARGET_DIR:-target}
mkdir -p dist
rustup target add "$t" >/dev/null
cargo zigbuild --locked --release --target "$t" -p warpzone-server
cp "$T/$t/release/warpzone-server" "dist/warpzone-server-$V-$a-linux-musl"
ls -l dist
