#!/bin/bash
# Build and package libwarpzone (crates/capi) for one target into dist/:
#     scripts/ci/libwarpzone.sh <package target>
#   x86_64-linux-gnu         libwarpzone.a + .so, glibc 2.28+        (Linux, zig)
#   aarch64-linux-gnu        libwarpzone.a + .so, glibc 2.27+        (Linux, zig)
#   x86_64-windows-gnu       libwarpzone.a, warpzone.dll, libwarpzone.dll.a and
#   i686-windows-gnu         warpzone.lib (MSVC/clang-cl/lld-link)   (Linux, zig)
#   universal-apple-darwin   libwarpzone.a, arm64 + x86_64, macOS 11+ (macOS)
#   aarch64-linux-android    libwarpzone.a, API 21+                  (Linux, $ANDROID_NDK_HOME)
#   armv7-linux-androideabi
#   x86_64-linux-android
# Each package (libwarpzone-<version>-<target>.tar.gz, .zip for Windows) holds
# lib/, include/warpzone.h, NATIVE_LIBS.txt, the licences and
# THIRD-PARTY-NOTICES.html (from notices/capi.html: tools/third-party-notices.sh).
# The default server comes from WARPZONE_DEFAULT_SERVER at build time.
set -euo pipefail
cd "$(dirname "$0")/../.."
name=${1:?usage: scripts/ci/libwarpzone.sh <package target>}
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=dist
mkdir -p "$out"
[ -s notices/capi.html ] || { echo "notices/capi.html is missing (tools/third-party-notices.sh warpzone-capi notices/capi.html)" >&2; exit 1; }
T=${CARGO_TARGET_DIR:-target}
d=libwarpzone-$V-$name

pkg() { # pkg <native libs line> <files...>
    local libs=$1; shift
    rm -rf "${out:?}/$d" && mkdir -p "$out/$d/lib" "$out/$d/include"
    cp crates/capi/include/warpzone.h "$out/$d/include/"
    cp "$@" "$out/$d/lib/"
    cp LICENSE-MIT LICENSE-APACHE "$out/$d/"
    cp notices/capi.html "$out/$d/THIRD-PARTY-NOTICES.html"
    echo "$libs" > "$out/$d/NATIVE_LIBS.txt"
}
tgz() { tar -C "$out" -czf "$out/$d.tar.gz" "$d" && rm -rf "${out:?}/$d"; }
zip_() { (cd "$out" && rm -f "$d.zip" && python3 -m zipfile -c "$d.zip" "$d") && rm -rf "${out:?}/$d"; }

linux() { # linux <rust target> <glibc>
    rustup target add "$1" >/dev/null
    cargo zigbuild --locked --release --target "$1.$2" -p warpzone-capi
    local r=$T/$1/release
    pkg "native-static-libs: -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc" "$r/libwarpzone.a" "$r/libwarpzone.so"
    tgz
}

# Windows: the DLL is linked with an explicit .def of every wz_* function
# (rustc's own export list does not reach zig's lld); i686 also needs
# binutils' dlltool for raw-dylib imports.
windows() { # windows <rust target> <dlltool machine>
    local t=$1 m=$2 U def flags got n
    rustup target add "$t" >/dev/null
    mkdir -p "$T"
    def=$(cd "$T" && pwd)/warpzone.def
    { echo "LIBRARY warpzone.dll"; echo "EXPORTS"; grep -rh -A2 "no_mangle" crates/capi/src | grep -o "fn wz_[a-z0-9_]*" | sed 's/^fn /    /' | sort -u; } > "$def"
    n=$(grep -c "    wz_" "$def")
    U=$(echo "$t" | tr 'a-z-' 'A-Z_')
    flags="-Clink-arg=$def"
    [ "$m" = i386 ] && flags="$flags -Cdlltool=$(command -v x86_64-w64-mingw32-dlltool)"
    env "CARGO_TARGET_${U}_RUSTFLAGS=$flags" cargo zigbuild --locked --release --target "$t" -p warpzone-capi
    local r=$T/$t/release
    got=$(objdump -p "$r/warpzone.dll" | sed -n '/Ordinal\/Name/,/^$/p' | grep -c "\] wz_" || true)
    [ "$got" = "$n" ] || { echo "$t: warpzone.dll exports $got of $n wz_* functions" >&2; exit 1; }
    zig dlltool -m "$m" -d "$def" -l "$r/warpzone.lib"
    pkg "native-static-libs: -lkernel32 -ladvapi32 -lntdll -luserenv -lws2_32 -lbcrypt -ldbghelp -lsynchronization" \
        "$r/libwarpzone.a" "$r/warpzone.dll" "$r/libwarpzone.dll.a" "$r/warpzone.lib"
    zip_
}

android() { # android <rust target> <clang prefix>
    local t=$1 clang=$2 U nb
    : "${ANDROID_NDK_HOME:?ANDROID_NDK_HOME must point at the NDK}"
    nb=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
    rustup target add "$t" >/dev/null
    U=$(echo "$t" | tr 'a-z-' 'A-Z_')
    env "CARGO_TARGET_${U}_LINKER=$nb/$clang-clang" "CC_${t//-/_}=$nb/$clang-clang" "AR_${t//-/_}=$nb/llvm-ar" \
        cargo build --locked --release --target "$t" -p warpzone-capi
    pkg "native-static-libs: -llog -ldl -lm -lc" "$T/$t/release/libwarpzone.a"
    tgz
}

case $name in
    x86_64-linux-gnu) linux x86_64-unknown-linux-gnu 2.28 ;;
    aarch64-linux-gnu) linux aarch64-unknown-linux-gnu 2.27 ;;
    x86_64-windows-gnu) windows x86_64-pc-windows-gnu i386:x86-64 ;;
    i686-windows-gnu) windows i686-pc-windows-gnu i386 ;;
    universal-apple-darwin)
        for t in aarch64-apple-darwin x86_64-apple-darwin; do
            rustup target add "$t" >/dev/null
            MACOSX_DEPLOYMENT_TARGET=11.0 cargo rustc --locked --release --target "$t" -p warpzone-capi --lib --crate-type staticlib
        done
        mkdir -p "$T/universal-apple-darwin"
        lipo -create -output "$T/universal-apple-darwin/libwarpzone.a" \
            "$T/aarch64-apple-darwin/release/libwarpzone.a" "$T/x86_64-apple-darwin/release/libwarpzone.a"
        pkg "native-static-libs: -framework CoreFoundation -liconv -lSystem -lc -lm" "$T/universal-apple-darwin/libwarpzone.a"
        tgz ;;
    aarch64-linux-android) android aarch64-linux-android aarch64-linux-android21 ;;
    armv7-linux-androideabi) android armv7-linux-androideabi armv7a-linux-androideabi21 ;;
    x86_64-linux-android) android x86_64-linux-android x86_64-linux-android21 ;;
    *) echo "unknown package target $name" >&2; exit 1 ;;
esac
ls -l "$out"
