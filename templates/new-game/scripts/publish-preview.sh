#!/bin/bash
# Build Linux and Android and publish them to the Warpzone server as a preview:
# the launchers pick it up by themselves, within minutes.
#
#   1. raise `version` in Cargo.toml: a published version never changes
#   2. scripts/publish-preview.sh [--notes FILE]
#
# Stops with an error and a non-zero exit if the version is unchanged, a build or
# upload fails, or the server does not state what was sent. Takes
# WARPZONE_PUBLISH_TOKEN, else secrets/publish-token here, else the platform's
# ../warpzone/secrets/publish-token. Never print the token.
set -euo pipefail
cd "$(dirname "$0")/.."
. ./env.sh
die() { echo "publish-preview: $*" >&2; exit 1; }

KEY=__GAME_KEY__
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
notes=
while [ $# -gt 0 ]; do
    case $1 in
        --notes) notes=${2:?--notes needs a file}; shift ;;
        *) die "unknown argument $1" ;;
    esac
    shift
done
[ -z "$notes" ] || [ -f "$notes" ] || die "$notes: no such file"

if [ -z "${WARPZONE_PUBLISH_TOKEN:-}" ]; then
    for f in secrets/publish-token ../warpzone/secrets/publish-token; do
        if [ -s "$f" ]; then
            WARPZONE_PUBLISH_TOKEN=$(cat "$f")
            break
        fi
    done
fi
[ -n "${WARPZONE_PUBLISH_TOKEN:-}" ] || die "no publish token: set WARPZONE_PUBLISH_TOKEN"
export WARPZONE_PUBLISH_TOKEN

code=$(curl -s -o /dev/null -w '%{http_code}' -m 10 "$WARPZONE_SERVER/api/v1/games/$KEY/releases/$V") || die "the server at $WARPZONE_SERVER does not answer"
case $code in
    200) die "$KEY $V is already published: the version is unchanged. Raise it in Cargo.toml" ;;
    404) ;;
    *) die "the server at $WARPZONE_SERVER answers HTTP $code" ;;
esac

bash scripts/build-linux.sh
bash scripts/build-android.sh

if [ -n "${WZ:-}" ]; then
    [ -x "$WZ" ] || die "WZ=$WZ is not a program"
else
    # The platform's own command line tool, built here: ../warpzone only has to be readable.
    cargo build --manifest-path ../warpzone/Cargo.toml --locked --target-dir target/wz -p warpzone-cli
    WZ=target/wz/debug/wz
fi
args=(--prerelease --descriptor "packaging/warpzone/$KEY.toml")
[ -z "$notes" ] || args+=(--notes "$notes")
out=$("$WZ" --server "$WARPZONE_SERVER" publish "$KEY" "$V" "${args[@]}" \
    "build/dist/$KEY-$V-linux-x86_64.tar.gz" "build/dist/$KEY-$V-android.apk") || die "the upload failed"
echo "$out"
grep -q '^linux ' <<<"$out" || die "the release has no Linux build: check the asset pattern in the descriptor"
grep -q '^android ' <<<"$out" || die "the release has no Android build: check the asset pattern in the descriptor"
grep -q "^$KEY $V is live$" <<<"$out" || die "$V is published, but it is not what players are offered"
