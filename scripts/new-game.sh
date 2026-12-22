#!/bin/bash
# Start a game from templates/new-game: scripts/new-game.sh <key> "<name>" [dir]
# <key> is its id: 2-40 of a-z 0-9 -, starting with a letter. The default folder is next to this
# repository, so the template's path dependencies on ../warpzone work.
# Makes a git repository with a first commit, then:
#   cd <dir> && scripts/fetch-tools.sh
set -euo pipefail
ROOT=$(cd -- "$(dirname -- "$0")/.." && pwd)
die() { echo "new-game: $*" >&2; exit 1; }

[ $# -ge 2 ] || die "usage: scripts/new-game.sh <key> \"<name>\" [dir]"
key=$1 name=$2 dir=${3:-$ROOT/../$key}
# Also a cargo package name, which cannot start with a digit.
[[ $key =~ ^[a-z][a-z0-9-]{1,39}$ ]] || die "$key: a key is 2-40 of a-z 0-9 -, starting with a letter"
[ "$key" != launcher ] || die "launcher is the launcher's own name"
# The name lands in TOML, XML and Fluent as it is.
[[ $name =~ ^[^\"\\\&\<\>{}]+$ ]] || die "a name cannot contain any of \" \\ & < > { }"
[ ! -e "$dir" ] || die "$dir already exists"

# An Android package name has no dashes.
android=${key//-/_}
channel=$(sed -n 's/^channel = "\(.*\)"/\1/p' "$ROOT/rust-toolchain.toml")

mkdir -p "$dir"
cp -a "$ROOT/templates/new-game/." "$dir/"
dir=$(cd -- "$dir" && pwd)
mv "$dir/packaging/warpzone/__GAME_KEY__.toml" "$dir/packaging/warpzone/$key.toml"
mkdir -p "$dir/assets/fonts"
cp "$ROOT"/assets/fonts/RussoOne-* "$ROOT"/assets/fonts/NotoSansSC-* "$dir/assets/fonts/"
cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$dir/"

export key name channel android_package="gg.warpzone.$android"
grep -rlI '__[A-Z_]*__' "$dir" | while IFS= read -r f; do
    python3 -I - "$f" <<'PY'
import os, sys
path = sys.argv[1]
text = open(path, encoding="utf-8").read()
for placeholder, value in {
    "__GAME_KEY__": os.environ["key"],
    "__GAME_NAME__": os.environ["name"],
    "__RUST_CHANNEL__": os.environ["channel"],
    "__ANDROID_PACKAGE__": os.environ["android_package"],
}.items():
    text = text.replace(placeholder, value)
open(path, "w", encoding="utf-8").write(text)
PY
done
! grep -rlI '__GAME_\|__RUST_\|__ANDROID_' "$dir" || die "placeholders left in $dir"

git -C "$dir" init -q -b main
git -C "$dir" add -A
git -C "$dir" -c user.name=Warpzone -c user.email=347110365+warpzone-gg@users.noreply.github.com commit -q -m "$name: from the Warpzone template"
echo "$dir"
