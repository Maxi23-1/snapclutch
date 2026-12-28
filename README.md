<div align="center">

<img src="packaging/icon.svg" width="88" alt="">

# Snapclutch

A free and open source game recorder that keeps the last moments of your game, saves them with one key,
and has a video editor, a picture editor and a snipping tool built in.

[**Download**](https://github.com/Maxi23-1/snapclutch/releases/latest) ·
[Guides](docs/guide/README.md) ·
[How it compares](#how-it-compares) ·
[Questions](#questions)

[![CI](https://github.com/Maxi23-1/snapclutch/actions/workflows/ci.yml/badge.svg)](https://github.com/Maxi23-1/snapclutch/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-e8a401)](LICENSE)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/library-light.webp">
  <img src="docs/images/library-dark.webp" alt="The library: clips of several games, sorted by day, with a Copy button on each">
</picture>

</div>

You play. Something great happens. You press <kbd>F8</kbd>, and the last 30 seconds are a video. One click on **Copy**
makes it small enough for Discord, and you paste it into the chat. No account, no uploads, no ads, no watermark.

> The games in all pictures here are invented and drawn for this page. They are examples, not somebody's real clips.

## Install

Everything is on the page of the [latest release](https://github.com/Maxi23-1/snapclutch/releases/latest). If that page is
empty, the first version has not been published yet.

| System | File | |
| --- | --- | --- |
| Windows 10 and 11 | `…_x64-setup.exe` | Installs for you alone and needs no administrator |
| Windows, portable | `…_x64-portable.zip` | Unpack it anywhere. Settings stay in the folder next to it |
| macOS 13 or later | `….dmg` | For Intel and Apple silicon. Never tried on a real Mac yet |
| Linux | `….AppImage`, `….deb`, `….rpm` | Needs [gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/). Never tried on a real desktop yet |

Snapclutch is young and made on Windows. The versions for macOS and Linux are complete enough to try, but nobody has run
them on real hardware so far. [What works where](docs/PLATFORMS.md) says exactly what to expect.

The installers are not signed yet, so your system will warn you. [Here is why, and what to do](#questions).

New here? Start with [Install and first start](docs/guide/install.md).

## What it does

### Saves what just happened

The replay keeps the last minute, or up to 20 minutes, while you play. A key saves as much of it as you like: 30 seconds
on one key, two minutes on another. The game, your microphone and everything else each get a track of their own, so
you can mute your friends or your own shouting later. You can also record by hand, with pauses and bookmarks.

[Clips and shortcuts](docs/guide/clips.md) · [Recording by hand](docs/guide/recording.md)

### Makes clips fit

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/clip-light.webp">
  <img src="docs/images/clip-dark.webp" alt="A trimmed clip with the list of sizes for Discord, each with the quality to expect">
</picture>

Say how large a file may be, and Snapclutch finds the picture size and frame rate that look best in it. You see the
quality to expect before anything is made. If a clip is too long to look good, it says so, and offers to split it into
parts, to shorten it, or to use the smallest size that still looks fine.

[Sharing on Discord](docs/guide/sharing.md)

### Edits videos

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/editor-light.webp">
  <img src="docs/images/editor-dark.webp" alt="The video editor with six clips, a text, the sounds of game and microphone, and music">
</picture>

A timeline with layers, not only a trim bar. Split and join clips, change the speed, turn a clip into a vertical video,
add texts, 60 picture effects, 24 transitions and 35 sound effects, draw volume lines, clean up a voice, and bring in
music, sounds and videos from the web.

[The video editor](docs/guide/video-editor.md)

### Takes and edits pictures

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/image-light.webp">
  <img src="docs/images/image-dark.webp" alt="The picture editor with an arrow, a text, a spotlight and numbered steps on a screenshot">
</picture>

A screenshot key, a snipping tool that takes a part of the screen as a picture or as a video, and an editor with layers,
arrows, texts, numbered steps, blurring and a background remover.

[Screenshots, snips and pictures](docs/guide/screenshots.md)

### Stays out of the way

Snapclutch lives next to the clock. The window is a separate part that is gone a minute after you close it, or at once for a game. Recording runs on the
video encoder of your graphics card, the part that games do not use. Nothing is put into the game itself.

[Settings for performance](docs/guide/performance.md)

## How it compares

As of 27 December 2026. What others do comes from
[our notes with every source and its date](docs/research/competitors.md), mostly from their own pages. **Unverified**
means that we found no source we could open. It does not mean no. Is something wrong or old?
[Tell us](https://github.com/Maxi23-1/snapclutch/issues/new/choose).

| | Snapclutch | Medal | OBS Studio | NVIDIA App | Steam Game Recording | Xbox Game Bar |
| --- | --- | --- | --- | --- | --- | --- |
| Price | Free | Free, Premium $9.99 a month | Free | Free | No paid tier mentioned | Part of Windows |
| License | GPL-3.0-or-later | Proprietary | GPL-2.0-or-later | Proprietary | Proprietary | Unverified |
| Runs on | Windows 10 and 11. macOS and Linux untested | Windows, Android, iOS | Windows, macOS, Linux | Windows with an NVIDIA card | Windows, Linux, Steam Deck | Windows |
| Account | None | Its own pages disagree | None mentioned | Not needed | Steam account, and only games run through Steam | Unverified |
| Longest replay | 20 minutes | 20 minutes | 6 hours, if memory allows | Unverified | You set it, 120 minutes at first | Unverified |
| Highest frame rate | 144 | 144 | Unverified | 240 on newer cards | Unverified | 60, from 2019 |
| Formats | H.264, HEVC, AV1 | H.264, H.265, AV1 in early access | H.264, HEVC, AV1 | H.264, HEVC, AV1 | H.264, HEVC | Unverified |
| Separate sound tracks | Game, microphone, the rest, one program | Yes, by program | Yes, up to 6 | Microphone apart | Unverified | Unverified |
| Editor | Timeline with layers, effects, text, sound | Trim, montage, text, effects, vertical | None listed | Unverified | Cut and mark | Unverified |
| Makes a file fit a size | Yes | Unverified | Unverified | Unverified | Unverified | Unverified |
| Copies the clip, ready to paste | Yes | Unverified | Unverified | Unverified | Yes | Unverified |
| Watermark | None | Not on your files. On downloads of uploaded clips in the free plan | None mentioned | Unverified | Unverified | Unverified |
| Ads | None | Yes, without Premium | None mentioned | Unverified | Unverified | Unverified |
| Hosting, feed, community | **None** | **Yes** | None mentioned | Unverified | A link that lasts 2 days | Unverified |
| Live streaming | **None** | Unverified | **Yes** | Unverified | Unverified | Unverified |

**When something else is the better choice**

- **Medal**, if you want clips to be online by themselves, with links, a feed, friends and an app for the phone.
  Snapclutch makes files, and nothing more happens to them.
- **OBS Studio**, if you stream or want scenes, cameras and full control. It has years of use on three systems behind it.
- **NVIDIA App**, if you have such a card and want the highest frame rates or HDR. Snapclutch turns HDR into ordinary
  colors.
- **Steam Game Recording**, if all your games are there, above all on a Steam Deck.
- **Xbox Game Bar**, if you clip once a month and want to install nothing.
- **[gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/)** with its own interface, if you are on
  Linux and want something proven. Snapclutch uses it there itself.
- **Outplayed**, if automatic highlights matter most. Snapclutch knows the moments of two games: League of Legends and
  Counter-Strike 2.

Discord has [clips of its own](https://support.discord.com/hc/en-us/articles/16861982215703) too: in early access for
Nitro members on Windows, and announced for everybody in 2027.

## What it costs your game

<!-- benchmarks:start -->
**The comparison with other recorders has not been made yet**, so there is no number here that says who is faster.
The [program that measures](bench) and [its method](docs/BENCHMARKS.md) are public, and the results will be
published whether they favour Snapclutch or not.

What was measured during development, on one busy computer with another recorder running
(Ryzen 7 5800X, GeForce RTX 3070, Windows 11, 27 December 2026), while recording 1080p at 60 frames per second, H.264 with
20 Mbit/s and three tracks that all had sound:

| | |
| --- | --- |
| Processor | About 7% of one core |
| Graphics card | 0.04% of its shader part, 10% of its video encoder |
| Memory | 185 MB reserved with a replay of 46 MB, 95 MB of it really in memory |

In a game that used 97% of the graphics card, the difference with and without recording was smaller than the
difference between two runs of the same game. That does not prove that there is none.
[All measurements and their limits](docs/research/capture-windows.md).
<!-- benchmarks:end -->

## Privacy

There is no account and no telemetry, and your clips are never uploaded. Here is everything the program contacts:

| When | What | Why |
| --- | --- | --- |
| Shortly after the start and every six hours | `github.com` | Asks for a newer version. *Settings → Language and start → Look for updates* switches it off |
| At the first start, and again if a download from a site stops working | `github.com` | Gets FFmpeg, yt-dlp and QuickJS, which edit and fetch videos |
| During the installation on Windows, only if it is missing | Microsoft | Gets WebView2, the part of Windows that shows the window |
| Only when you search or paste a link | YouTube, YouTube Music, TikTok, Instagram, SoundCloud, Myinstants, Voicemod, Spotify, Apple Music, Tidal, Deezer, or the site of your link | Finds and fetches sounds and videos |
| Only when you search for pictures | Bing, Imgflip, Tenor, Openverse, Wikimedia Commons | Finds pictures for the editor |

These sites see your internet address, as with any browser, and small preview pictures come straight from them. Automatic
clips ask League of Legends or Counter-Strike 2 on your own computer only. Voice phrases are recognised by Windows on
your computer. Both are off until you switch them on.

## Questions

<details>
<summary><b>Windows says that the publisher is unknown. Is that normal?</b></summary>

Yes. A certificate that Windows trusts costs money every year, and the project does not have one yet. SmartScreen warns
about every program like that. If you got the file from
[the releases of this project](https://github.com/Maxi23-1/snapclutch/releases/latest), choose **More info** and then
**Run anyway**. If you would rather not trust a file, you can [build it yourself](CONTRIBUTING.md#work-on-the-code).

On macOS, open it once, then allow it under *System Settings → Privacy & Security → Open Anyway*.
</details>

<details>
<summary><b>Can I get banned for using it?</b></summary>

Snapclutch puts nothing into a game and does not read its memory. It asks Windows for the picture, as a screen
share does. No recorder can promise what an anti-cheat will think tomorrow, so we do not either.
</details>

<details>
<summary><b>Does it write to my disk all the time?</b></summary>

No. The replay is held in memory, 512 MB at most unless you change that. A longer replay goes on in one file that is
used over and over. If you do not want that, switch off *Settings → Recording → Continue on disk*, and the replay gets
shorter instead.
</details>

<details>
<summary><b>My clip is still too large for Discord.</b></summary>

Use **Copy** and not the file from the folder: only the copy is made to fit. Discord allows 20 MB for free, 50 MB with
Nitro Basic and 1 GB with Nitro. [More about sizes](docs/guide/sharing.md).
</details>

<details>
<summary><b>Which games does it know?</b></summary>

More than 300 are in its list. It also takes a program for a game if it fills the screen and draws like one. Any other
program can be
[added with two clicks](docs/guide/games.md).
</details>

<details>
<summary><b>Do I need a strong computer?</b></summary>

You need graphics that can encode video. Most computers made for games have that, also those with graphics inside the
processor. Snapclutch tests yours at the first start and picks what fits. If nothing can, the processor does the work,
and you will feel that in games.
</details>

<details>
<summary><b>In which languages is it?</b></summary>

In 25. The translations were made by a machine, so
[corrections from people who speak them](CONTRIBUTING.md#translate) are very welcome.
</details>

Something does not work? [Solving problems](docs/guide/problems.md) has the usual reasons.

## Guides

1. [Install and first start](docs/guide/install.md)
2. [Clips and shortcuts](docs/guide/clips.md)
3. [Recording by hand](docs/guide/recording.md)
4. [Screenshots, snips and pictures](docs/guide/screenshots.md)
5. [The library](docs/guide/library.md)
6. [The video editor](docs/guide/video-editor.md)
7. [Sharing on Discord](docs/guide/sharing.md)
8. [Games and automatic clips](docs/guide/games.md)
9. [Settings for performance](docs/guide/performance.md)
10. [Solving problems](docs/guide/problems.md)

## Take part

Reports, translations, games for the list, effects and fixes all help. So does trying it on a real Mac or on Linux.
[CONTRIBUTING.md](CONTRIBUTING.md) says how, and [how it works inside](docs/ARCHITECTURE.md) explains the code.
Please report security problems [in private](SECURITY.md).

## License and thanks

Snapclutch is free software under the [GNU General Public License, version 3 or later](LICENSE).

It stands on the work of others: [FFmpeg](https://ffmpeg.org), [yt-dlp](https://github.com/yt-dlp/yt-dlp),
[QuickJS](https://github.com/quickjs-ng/quickjs), [Tauri](https://tauri.app), [Svelte](https://svelte.dev),
[wgpu](https://wgpu.rs) and, on Linux, [gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/).
Its sound engine comes from [Yapdeck](https://github.com/Maxi23-1/yapdeck), a sister project.

Medal, OBS Studio, NVIDIA, Steam, Xbox, Discord and all other names belong to their owners. Snapclutch has nothing to do
with them.
