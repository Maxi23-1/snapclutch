# Our own FFmpeg

Snapclutch fetches FFmpeg once, on its first start. The builds that others publish are over 80 MB, so this makes one
with only what the app needs, below 15 MB to download.

- `sources.txt` pins every source by version and SHA-256.
- `build.sh` builds one system. Windows is built on Linux with MinGW.
- `check.sh` does with the result what the app does with it. It also runs with any other FFmpeg.
- `.github/workflows/ffmpeg.yml` does all of that for four systems and publishes a release.

## A new build

1. On GitHub: Actions, **FFmpeg**, *Run workflow*. Or `gh workflow run ffmpeg.yml`. Without *publish*, the files are only
   attached to the run, which is good for a try.
2. With *publish* it makes the release `ffmpeg-<version>`. If that exists already, give it a *suffix* such as `-2`,
   because the app trusts checksums and a published file must never change.
3. Copy the version, the address and the checksums from `SHA256SUMS` into `crates/sources/src/tools/ffmpeg.rs`.

The release also has the sources, as the GPL asks. The program is under GPL-3.0 because of x264 and `--enable-version3`.

There is no encoder for HEVC on the processor (x265 is large, and HEVC does not play everywhere). HEVC comes from the
graphics card or not at all.
