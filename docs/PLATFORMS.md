# What works where

Snapclutch is developed on Windows. The backends for macOS and Linux are complete, but **neither has ever run on
a real Mac or on a real Linux desktop**. This page says what is there, how it was checked and what is missing.

| Mark | Meaning |
| --- | --- |
| ✅ | Works on the system that Snapclutch is developed on |
| 🟡 | Written and checked as far as possible without that system, **never run on real hardware** |
| ⚠️ | Works only partly. The text says how |
| ❌ | Not there |

The column for Windows says what the code there does. It was not tested again for this page. For macOS and Linux
nothing has a ✅.

## Recording

| | Windows 10 and 11 | macOS 13 and later | Linux |
| --- | --- | --- | --- |
| Way | Windows Graphics Capture or Desktop Duplication, own encoding | ScreenCaptureKit, VideoToolbox | [gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/) 5.0 or later, which has to be installed |
| A window | ✅ | 🟡 | X11: 🟡. Wayland: 🟡 through the portal of the desktop, which asks once per game. Without a portal the whole screen |
| A monitor | ✅ | 🟡 | 🟡 On Wayland it needs the helper `gsr-kms-server` with its rights, which packages set up. Otherwise the system asks for a password |
| H.264 | ✅ | 🟡 | 🟡 VA-API, NVENC, or the processor |
| HEVC | ✅ if the card can | 🟡 if the Mac can, as all with Apple silicon | 🟡 if the card can |
| AV1 | ✅ if the card can | 🟡 only if macOS lists an encoder for it | 🟡 if the card can |
| A screen in HDR | ⚠️ recorded as SDR, with its brightness converted | ⚠️ 🟡 recorded as SDR, macOS converts it | ❌ nothing is done about it, so colours may be wrong |
| Replay in memory, saving, full recordings | ✅ | 🟡 | 🟡 |
| Window grows after the start | ✅ | 🟡 | X11: 🟡 starts again. Portal: decided by the desktop |
| Screenshot | ✅ | 🟡 in the size of the recording | 🟡 a second short run of gpu-screen-recorder. For a window on Wayland the desktop may ask again |

## Sound

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Only the game | ✅ | 🟡 | 🟡 with PipeWire. ❌ with PulseAudio alone: one track with everything |
| Everything but the game | ✅ | 🟡 | 🟡 with PipeWire |
| One chosen program | ✅ | 🟡 by name, file name or bundle identifier | 🟡 with PipeWire, by the name it plays under |
| Microphone | ✅ | 🟡 | 🟡 |
| Mute while recording | ✅ | 🟡 | 🟡 up to one block of 21 ms late |
| Volume before encoding | ✅ | 🟡 | ❌ gpu-screen-recorder has no setting for it. A warning says so |
| Microphone in mono | ✅ | 🟡 | ❌ always two channels |
| List of microphones and programs in the settings, level meters | ✅ | ❌ `app/src/levels/none.rs` | ❌ the same |

Until `levels` has something for macOS and Linux, a user cannot choose a microphone there and gets the usual one.

## Around the recording

| | Windows | macOS | Linux X11 | Linux Wayland |
| --- | --- | --- | --- | --- |
| Global hotkeys | ✅ keyboard and mouse buttons, and the game still gets the key | ⚠️ 🟡 keyboard only, and the key is **taken away from the game** | ⚠️ 🟡 as on macOS | ❌ see below |
| Hold and double press | ✅ | 🟡 | 🟡 | ❌ |
| Several keys at once, such as Q and E | ✅ also with mouse buttons | ❌ see below | ❌ see below | ❌ |
| Notice over the game | ✅ | ❌ only the sound | ❌ only the sound | ❌ only the sound |
| Sound after saving | ✅ | 🟡 | 🟡 | 🟡 |
| Voice phrases | ✅ if Windows has a recogniser for the language | ❌ | ❌ | ❌ |
| Automatic events, League of Legends | ✅ | 🟡 | ❌ the game does not run there | ❌ |
| Automatic events, Counter-Strike 2 | ✅ | ❌ the game does not run there | 🟡 | 🟡 |
| Finding games | ✅ by the window in front | 🟡 by the list of programs, every 5 seconds | 🟡 the same, also inside Wine and Proton | 🟡 the same |
| Pictures of games | ✅ | ❌ | ❌ | ❌ |

## Pictures of the screen

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Screenshot without a recorder | ✅ the game or its monitor | 🟡 `screencapture`, only the main screen | 🟡 the portal of the desktop, which may ask first |
| Choosing a part of the screen | ✅ our own tool | 🟡 the tool of macOS, `screencapture -i` | 🟡 the tool of the desktop, through its portal |
| Recording a part of the screen | ✅ with a frame and a bar that are not in the video | ❌ the recorder can, but there is nothing to choose it with | ❌ the same |
| Screen in HDR | 🟡 written, but never seen on such a screen | 🟡 macOS converts it | depends on the desktop |
| Picture on the clipboard | ✅ PNG and bitmap | 🟡 | 🟡 |
| Preview in the corner | ✅ | ❌ | ❌ |

### Games in full screen on Windows

Our tool never takes the focus, so a game in a window or in a window without a border does not notice it, and neither
does one in the full screen mode that Windows 10 and 11 give to most games. Such a game goes on below the frozen
picture. It also still hears the mouse if it reads it directly, so the view may turn while a region is chosen.

A game with the screen for itself ("exclusive full screen", mostly old ones) leaves no way to show anything over it
without minimising it. Then the shortcut takes a picture of the whole screen at once instead, and the one for videos
starts an ordinary recording.

A game that runs as administrator keeps its keys from us, for this shortcut as for all others.

### Hotkeys on Wayland

A program on Wayland cannot register keys by itself. What works today is a shortcut in the settings of the
desktop that runs `snapclutch --clip 30`; the running Snapclutch then saves the clip. What is missing is the
portal `org.freedesktop.portal.GlobalShortcuts`, which KDE Plasma, GNOME 48 and Hyprland have. It would belong into
`app/src/hotkeys/portable.rs`. It reports press and release, so holding a key would work too.

### Several keys at once

macOS and X11 let a program register one key with modifiers. For `KeyQ+KeyE` a program would have to read the whole
keyboard: with a tap of events on macOS, which needs the permission *Input Monitoring*, and with XInput 2 on X11. Both
would also end that the key is taken from the game. Until then such a shortcut is not registered, and the log says so.

### Notice

`app/src/notice/none.rs` shows nothing. On macOS a panel that does not take the focus could be drawn over most
games, and recordings of a window would not contain it. On Wayland only desktops with `wlr-layer-shell` allow
it, which GNOME does not have. A notification of the desktop would work everywhere, but most desktops hold it back
while a game fills the screen.

## What a user has to do

**macOS.** Allow Snapclutch under *Privacy & Security → Screen & System Audio Recording* and start it again, and
allow the microphone when asked. Since macOS 15 the system asks again from time to time. A signed build also needs
the entitlement `com.apple.security.device.audio-input`, or macOS refuses the microphone without asking. It is in
`packaging/macos/entitlements.plist`. The builds are signed without a certificate of Apple and not notarised, so macOS
refuses to open them until the user allows it under *Privacy & Security*.

**Linux.** Install gpu-screen-recorder. If it is missing, the recorder says how for the system it runs on. The
Flatpak of it is found too.

## How it was checked

| | macOS | Linux |
| --- | --- | --- |
| Compiles, no warnings from clippy | `aarch64-apple-darwin`, `x86_64-apple-darwin` | `x86_64-unknown-linux-gnu` |
| Decisions, parsing, timing, order of tracks | Tests that run on every system | Tests that run on every system, with a stream that FFmpeg wrote as gpu-screen-recorder does |
| As a whole | `crates/capture/tests/macos.rs`, **which no Mac has run yet**: drawings and tones through the real encoders into a replay, an MP4 and a PNG, which are read back | `crates/capture/tests/linux.rs`: the real backend with a **stand-in** for gpu-screen-recorder, which refuses options that the real one refuses. Ran on Linux in WSL |
| Real capture | `records_the_screen`, which has to be asked for with `--include-ignored` | Never. gpu-screen-recorder needs a graphics card with a driver, which neither Xvfb nor a runner on GitHub has |

What the options of gpu-screen-recorder mean comes from the source of 5.13.8 and 6.2.4.

First things to try on a real computer:

- macOS: whether the sound of the game and of everything else really are apart when three streams run at once;
  whether sound and picture are in sync; whether a microphone with 44.1 kHz goes to the audio queue.
- Linux: whether sound and picture are in sync with 5.x and with 6.x, because the two stamp sound differently;
  a game in Proton, whose sound can have another name than its program; the portal on GNOME and KDE.
