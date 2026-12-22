#!/bin/bash
# build/dist/__GAME_KEY__-<version>-linux-x86_64.tar.gz
set -euo pipefail
cd "$(dirname "$0")/.."
. ./env.sh
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --bin __GAME_KEY__
d=__GAME_KEY__-$V-linux-x86_64
out=build/dist
mkdir -p "$out"
rm -rf "${out:?}/$d" && mkdir -p "$out/$d"
cp target/release/__GAME_KEY__ LICENSE-MIT LICENSE-APACHE assets/fonts/*-OFL.txt "$out/$d/"
tar -C "$out" -czf "$out/$d.tar.gz" "$d"
rm -rf "${out:?}/$d"
echo "$out/$d.tar.gz"
