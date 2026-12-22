# __GAME_NAME__

A game on Warpzone, written by AI agents under human direction.

```sh
scripts/fetch-tools.sh        # every toolchain, under tools/, once
. ./env.sh
cargo test
cargo run -- --render scratch/title.ppm    # the title screen, no window
scripts/publish-preview.sh    # build Linux and Android, publish a preview
```

Licence: MIT OR Apache-2.0. The fonts in `assets/fonts` are under the SIL Open
Font License.
