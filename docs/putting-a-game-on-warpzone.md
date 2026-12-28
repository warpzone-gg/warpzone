# Putting a game on Warpzone

How a game's own repository gets onto [warpzone.gg](https://warpzone.gg): a
descriptor, the library (C/C++ or Rust), and releases published by the game's
own CI. The details of every feature are in the
[integration guide](integration.md); this page is the path from a repository
to a game in the launcher.

The examples use version `0.3.100` of this repository; pin the one you
build with and raise it deliberately.

## 1. The descriptor

Every game has one TOML file that tells the server and the launcher what it
is, how to install and start it, and what it supports. Keep it in the game's
repository as `packaging/warpzone/<id>.toml`; `wz publish --descriptor` sends
it with every release, so the server always has the one that matches.

```toml
id = "my-game"                    # stable, a-z 0-9 -; also the file name
name = "My Game"
tagline = "One line for the library tile."
# plays = "Some Game Gold Edition"  # the game whose files it plays, if any
tier = 2

# The releases live on the Warpzone server: `wz publish` puts them there.
[install]
hosted = true
assets = { linux = "my-game-*-linux-x86_64.tar.gz", windows = "my-game-*-windows-x86_64.zip", macos = "my-game-*-macos-universal.tar.gz", android = "my-game-*-android.apk" }

[launch]
exec = { linux = "my-game/my-game", windows = "my-game/my-game.exe", macos = "MyGame.app/Contents/MacOS/my-game", android = "org.example.mygame" }
join = ["--warpzone-join", "{room}"]
host = ["--warpzone-host"]

[rooms]
max_players = 4
presets = [{ id = "ffa", label = "free-for-all" }]
```

Every key, including `[features]`, `[[data]]` (original game files the
player must own) and achievements: [descriptors](descriptors.md). Check a
descriptor locally with `cargo run -p warpzone-server -- check-games <dir>`.

## 2. C and C++ games: libwarpzone

Every [release](https://github.com/warpzone-gg/warpzone/releases) of this
repository has a package per platform:

| Platform | Asset |
|---|---|
| Linux x86_64 (glibc 2.28+) | `libwarpzone-<v>-x86_64-linux-gnu.tar.gz` |
| Linux aarch64 (glibc 2.27+) | `libwarpzone-<v>-aarch64-linux-gnu.tar.gz` |
| Windows x86_64 (MinGW, or MSVC through `warpzone.lib`) | `libwarpzone-<v>-x86_64-windows-gnu.zip` |
| Windows i686 | `libwarpzone-<v>-i686-windows-gnu.zip` |
| macOS 11+, arm64 + x86_64 | `libwarpzone-<v>-universal-apple-darwin.tar.gz` |
| Android arm64-v8a, API 21+ | `libwarpzone-<v>-aarch64-linux-android.tar.gz` |
| Android armeabi-v7a | `libwarpzone-<v>-armv7-linux-androideabi.tar.gz` |
| Android x86_64 | `libwarpzone-<v>-x86_64-linux-android.tar.gz` |

Each unpacks to `libwarpzone-<v>-<target>/` with

* `include/warpzone.h` — the whole C API, documented in place;
* `lib/` — `libwarpzone.a` (and `libwarpzone.so` on Linux; `warpzone.dll`,
  `libwarpzone.dll.a` and `warpzone.lib` on Windows);
* `NATIVE_LIBS.txt` — the system libraries to link after the static library
  (first line, after `native-static-libs:`);
* `LICENSE` (MIT) and `THIRD-PARTY-NOTICES.html` — ship them
  with your game (the licence, say, as `LICENSE-warpzone`).

```sh
cc game.o libwarpzone/lib/libwarpzone.a $(head -1 libwarpzone/NATIVE_LIBS.txt | cut -d' ' -f2-) -o my-game
```

CMake:

```cmake
add_library(warpzone STATIC IMPORTED)
set_target_properties(warpzone PROPERTIES
  IMPORTED_LOCATION ${WARPZONE_DIR}/lib/libwarpzone.a
  INTERFACE_INCLUDE_DIRECTORIES ${WARPZONE_DIR}/include)
target_link_libraries(my-game PRIVATE warpzone pthread dl m)
```

The released packages talk to `https://warpzone.gg`. The client lifecycle,
rooms, ranked play, sync and the rest: [integration guide](integration.md).

## 3. Rust games: the crates

Depend on the crates of this repository, pinned to a release tag:

```toml
[dependencies]
warpzone-core = { git = "https://github.com/warpzone-gg/warpzone", tag = "v0.3.100" }
warpzone-kit = { git = "https://github.com/warpzone-gg/warpzone", tag = "v0.3.100" }
```

`warpzone-core` is the client (the same API as the C library, with Rust
types); `warpzone-kit` is the recommended features on top of it: seats and an account per
controller, the [warp menu](warp-menu.md), achievements, replays, translations
([kit](kit.md)). `warpzone-protocol` comes along with them.

## 4. Which server a build talks to

A build talks to the server compiled into it: `WARPZONE_DEFAULT_SERVER` at
build time, `https://warpzone.gg` when it is not set. **Public builds leave
it unset or set it to `https://warpzone.gg`** — never to anything with a key
or a private path in it. Builds for an instance of your own set it to that
instance ([self-hosting](self-hosting.md)).

## 5. Publishing releases

Make one program per system and give it to everybody: your website, GitHub
and the launcher hand out the same file. A separate Warpzone build is not
needed. If your releases are public on GitHub, leave the files there:
`wz publish … --files-at https://github.com/<owner>/<repo>/releases/download/<tag>`
tells the server names, sizes and hashes, and the launcher downloads from
GitHub. Create the GitHub release first. Upload files to Warpzone only if they
are not public elsewhere.

Releases go to warpzone.gg with `wz publish`, from the game's CI, after the
GitHub release with the same files exists:

```sh
wz publish my-game 1.2.0 --notes notes.md \
    --descriptor packaging/warpzone/my-game.toml \
    --files-at https://github.com/me/my-game/releases/download/v1.2.0 \
    my-game-1.2.0-linux-x86_64.tar.gz my-game-1.2.0-windows-x86_64.zip \
    my-game-1.2.0-macos-universal.tar.gz my-game-1.2.0-android.apk
```

`wz` reads the local files only for their sizes and hashes; nothing is
uploaded. Without `--files-at` the files go to the server
([hosted releases](descriptors.md#hosted-releases)).

* **The token.** Each game has its own publish token that can publish only
  that game, issued by the warpzone.gg operators (open an issue in this
  repository to ask). Keep it in the CI secret `WARPZONE_PUBLISH_TOKEN`; `wz`
  reads it from that variable. It never goes into the repository or a log.
* **The server** is `https://warpzone.gg` by default (`WARPZONE_SERVER` or
  `--server` for another).
* **A published version never changes**: raise the version for every release.
  The notes (`--notes`) are what players read in the launcher and on the
  website: what changed, in plain words. More: [cli](cli.md#publishing),
  [hosted releases](descriptors.md#hosted-releases).
* Asset names must match the descriptor's `[install] assets` patterns.

## 6. A GitHub Actions example

A release job for a C game that downloads libwarpzone and `wz` from this
repository's release at a pinned version, builds the Linux package and
publishes it on a tag. Add the other platforms the same way (the release
assets are listed above; `wz` is `wz-<v>-x86_64-unknown-linux-musl`,
`wz-<v>-aarch64-unknown-linux-musl`, `wz-<v>-x86_64-pc-windows-gnu.exe` and
`wz-<v>-universal-apple-darwin`).

```yaml
name: release
on:
  push:
    tags: ["v*"]

env:
  WARPZONE_VERSION: "0.3.100"
  WARPZONE_RELEASES: https://github.com/warpzone-gg/warpzone/releases/download

jobs:
  linux:
    runs-on: ubuntu-22.04
    permissions:
      contents: write
    steps:
      - uses: actions/checkout@v4
      - name: libwarpzone and wz
        run: |
          v=$WARPZONE_VERSION
          curl -fsSL "$WARPZONE_RELEASES/v$v/libwarpzone-$v-x86_64-linux-gnu.tar.gz" | tar -xz
          mv "libwarpzone-$v-x86_64-linux-gnu" libwarpzone
          curl -fsSLo wz "$WARPZONE_RELEASES/v$v/wz-$v-x86_64-unknown-linux-musl"
          curl -fsSLo SHA256SUMS "$WARPZONE_RELEASES/v$v/SHA256SUMS"
          grep " wz-$v-x86_64-unknown-linux-musl\$" SHA256SUMS | sed "s/wz-$v-x86_64-unknown-linux-musl/wz/" | sha256sum -c
          chmod +x wz
      - name: Build
        run: |
          version=${GITHUB_REF_NAME#v}
          make WARPZONE_DIR=$PWD/libwarpzone
          mkdir -p my-game && cp my-game LICENSE libwarpzone/THIRD-PARTY-NOTICES.html my-game/ && cp libwarpzone/LICENSE my-game/LICENSE-warpzone
          tar -czf "my-game-$version-linux-x86_64.tar.gz" my-game
      # The GitHub release first: the launcher downloads from there.
      - uses: softprops/action-gh-release@v2
        with:
          files: my-game-*-linux-x86_64.tar.gz
      - name: Publish to warpzone.gg
        env:
          WARPZONE_PUBLISH_TOKEN: ${{ secrets.WARPZONE_PUBLISH_TOKEN }}
        run: |
          version=${GITHUB_REF_NAME#v}
          ./wz publish my-game "$version" --notes notes.md \
              --descriptor packaging/warpzone/my-game.toml \
              --files-at "https://github.com/$GITHUB_REPOSITORY/releases/download/$GITHUB_REF_NAME" \
              "my-game-$version-linux-x86_64.tar.gz"
```

The same files go to everybody: the GitHub release is also your download
page, and Warpzone keeps only their names, sizes and hashes. With several
platforms, build each in its own job, collect the files as artifacts, put
them all on the GitHub release and run `wz publish` once with all of them: a
version is published in one go and never changes afterwards (a platform built
later joins with `wz publish --add`).

## 7. Before the first release

* The game starts and plays without Warpzone; online play is an addition.
* If it needs files of an original game, `[[data]]` in the descriptor tells
  the launcher what to look for, and it finds the player's own copy.
* `name` is the project's own name, and `plays` names the game whose files
  it plays, so the listing never reads as the original game
  ([descriptors](descriptors.md#top-level)).
* The [recommended features](warpzone-game.md) it supports are in its
  descriptor's `[features]`.
* The checklists at the end of the [integration guide](integration.md#checklists).
