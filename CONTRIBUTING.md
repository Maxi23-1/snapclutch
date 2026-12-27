# Contributing

Bug reports, translations, games for the list, effects, fixes and ideas are all welcome.

## Report a problem

Use the [issue forms](https://github.com/Maxi23-1/snapclutch/issues/new/choose). For anything about recording, the
graphics card, the driver, the game and the settings that *Automatic* chose help the most.

## Translate

Every language is one file in [`ui/src/i18n`](ui/src/i18n). Open the one you know, fix what sounds off and send a pull
request. Keep words in braces such as `{count}` exactly as they are. Words with `_one` and `_other` endings are
plurals: add `_few` or `_many` if your language needs them. For a new language, copy `en.json`, translate it and add its
name to `LANGUAGES` in [`ui/src/lib/i18n.svelte.ts`](ui/src/lib/i18n.svelte.ts).

## Try it on macOS or Linux

Snapclutch is developed on Windows. The recorders for macOS and Linux need people who run them on real computers:
[`docs/PLATFORMS.md`](docs/PLATFORMS.md) says what was never tried.

## Add an effect

Effects are small shader bodies in [`crates/montage/shaders`](crates/montage/shaders). The preview and the export run
the same text. [`crates/montage/PREVIEW.md`](crates/montage/PREVIEW.md) explains the rules.

## Work on the code

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) explains what lives where. You need
[Rust](https://rustup.rs), [Bun](https://bun.sh), CMake, a C++ compiler, and on Linux the
[libraries of Tauri](https://tauri.app/start/prerequisites/).

```sh
cd ui && bun install && bun run build && cd ..
cargo run --release -p snapclutch --features tauri/custom-protocol
```

Before you send a pull request:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
cd ui && bun run check && bun test
```

Three rules matter more than style:

1. The recorder never makes a game wait, and nothing runs while there is nothing to do.
2. A source file is never changed.
3. Nothing listens, watches or sends anything unless the user asked for it.

To work on the interface alone, `bun run dev` in `ui` opens it in a browser with invented clips. `ui/README.md` lists the
situations you can open. `SNAPCLUTCH_TIMING=1` prints how long each step of the start takes, and
`SNAPCLUTCH_DATA_DIR` uses another data folder, so that your own clips stay out of your experiments.

By contributing you agree that your work is published under the GPL-3.0-or-later license.
