# Contributing

Bug reports, translations, games for the list, effects, fixes and ideas are all welcome.

## Report a problem

Use the [issue forms](https://github.com/Maxi23-1/snapclutch/issues/new/choose). For anything about recording, the
graphics card, the driver, the game and the settings that *Automatic* chose help the most.

## Translate

Every language has two files: the window in [`ui/src/i18n`](ui/src/i18n), and the tray menu, notices and snipping tool in
[`app/tray`](app/tray). The present ones were made by a machine, so a reread by somebody who speaks the language is
worth a lot. Fix what sounds off and send a pull request.

- Keep words in braces such as `{count}` exactly as they are.
- In the window, words with `_one` and `_other` endings are plurals. Add `_few` or `_many` if your language needs them. A
  text that is missing there appears in English. The files for the tray must have all texts of `en.json`.
- For a new language, copy both `en.json` files, translate them, and add its name to `LANGUAGES` in
  [`ui/src/lib/i18n.svelte.ts`](ui/src/lib/i18n.svelte.ts).
- `bun scripts/translations.ts es` checks a language against the English texts.

## Try it on macOS or Linux

Snapclutch is developed on Windows. The recorders for macOS and Linux need people who run them on real computers:
[`docs/PLATFORMS.md`](docs/PLATFORMS.md) says what was never tried.

## Add an effect

Effects are small shader bodies in [`crates/montage/shaders`](crates/montage/shaders). The preview and the export run
the same text. [`crates/montage/PREVIEW.md`](crates/montage/PREVIEW.md) explains the rules.

## Work on the code

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) explains what lives where. You need [Rust](https://rustup.rs),
[Bun](https://bun.sh), CMake and a C++ compiler:

| System | Also needed |
| --- | --- |
| Windows | [Build Tools for Visual Studio](https://visualstudio.microsoft.com/downloads/) with *Desktop development with C++* |
| macOS | `xcode-select --install`, and CMake, for example from Homebrew |
| Debian, Ubuntu | `sudo apt install build-essential cmake libasound2-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev` |

For other kinds of Linux, see [what Tauri needs](https://tauri.app/start/prerequisites/). To record there, install
gpu-screen-recorder as well.

```sh
cd ui && bun install && bun run build && cd ..
cargo run --release -p snapclutch --features tauri/custom-protocol
```

Installers are built in `app`, with `windows.json`, `macos.json` or `linux.json`. On Linux that also needs
`patchelf rpm xdg-utils`.

```sh
bunx @tauri-apps/cli@2 build --config ../packaging/windows.json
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
With `SNAPCLUTCH_SOURCE=drawn` the recorder and the snipping tool invent their pictures instead of looking at the screen.

The pictures in the README and the guides come from `node scripts/pictures.ts`, and those of the snipping tool from
`node scripts/pictures/snips.ts` (only on Windows). Run them again when the window looks different. The games on them are
invented, so please add no pictures of real ones.

By contributing you agree that your work is published under the GPL-3.0-or-later license.
