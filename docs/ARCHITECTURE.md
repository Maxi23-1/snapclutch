# Architecture

Snapclutch is a small recorder with a window that only exists while you look at it. The recorder is Rust and
talks to the system directly. The window (Tauri 2 and Svelte 5, on the web view that the system already has) is
destroyed a minute after you close it, or at once for a game, and the browser engine goes with it.

```
app              Tauri shell: tray, hotkeys, library, settings, jobs, commands, the `snap` protocol
ui               Svelte front end
crates/core      Types that all parts share. Plain data.
crates/capture   Recorder backends for Windows, macOS and Linux, hardware detection
crates/replay    Replay buffer and MP4 writer. Pure Rust.
crates/media     Everything that needs FFmpeg: reading, thumbnails, conversions, fitting a size
crates/montage   The video editor: projects, picture effects, renderer, export
crates/studio    The sound editor inside the video editor
crates/dsp       Sound effects
crates/playback  Plays the editor's sound
crates/beat      Finds the beat of a song
crates/stretch   Changes speed and pitch independently
crates/sources   Search and downloads
crates/snip      Freezes the screen to take a part of it, the preview after that, pictures on the clipboard
bench            Measures this and other recorders
```

`dsp`, `playback`, `studio`, `beat`, `stretch` and `sources` come from
[Yapdeck](https://github.com/Maxi23-1/yapdeck), by the same author and under the same license.

## Why these choices

- **Rust without a runtime** for what runs next to a game: no garbage collector, no browser, no FFmpeg in the
  background process.
- **The system's encoder interface, directly.** Pictures stay on the graphics card from the capture to the
  encoder. Only compressed packets reach normal memory.
- **A web view for the window**, because an editor needs video playback, text and accessibility, and every
  system already has one. It costs memory only while it is open.
- **FFmpeg as a separate program**, for editing and conversion only. It is fetched once, on the first start, so
  the installer stays small. Recording and saving clips never need it.

## Rules

1. The recorder never makes the game wait. If the graphics card is busy, a frame of the recording is dropped.
2. Nothing is written to disk until a clip is saved, unless the replay is longer than the memory it may use and
   the user allows a small ring file.
3. Nothing runs while there is nothing to do. No polling where the system can notify.
4. A source file is never changed.
5. What the preview shows is what the export makes: both run the same shader bodies and the same sound mixer.
6. No feature that listens or watches for more than the user asked is on by default.

## Recording

`capture::start` returns a `Recorder`. Its video thread takes a picture from the system, scales and converts it on
the graphics card and hands it to the encoder. Each sound has its own thread, clock correction and AAC encoder.
All packets go to `replay::Replay`, which knows nothing about systems and keeps whole groups of pictures, in memory
first and then in a ring file. Saving takes references to the packets, so recording goes on, and writes an MP4
that starts on a key frame, with one track per sound.

The moment of the key counts and not the disk: `Recorder::snapshot` holds on to the packets, and only then is a folder
looked for. If the clips folder does not work, the same snapshot goes into another one. When a game ends, `end_capture`
stops everything but the replay, which can be saved for a minute (`record/state.rs`), unless another game needs the
memory. What a computer can do is looked at when a game begins, and stays the same for its recorder until it ends.

By hand, there is no replay: `capture` is only started with the key, writes to the file from its first picture on and
is gone with the end of the recording. A pause is cut out by the times of the packets, so nothing is encoded meanwhile.
Bookmarks take their place from the recorder, which knows how much is in the file.


## The window

A web view takes 300 to 400 ms to start, most of it for its processes, and no setting makes that shorter. So a small
native window with the same colours and shapes lies in its place after about 60 ms (`window/cover.rs`) and goes once the
page has drawn its first picture. A closed window is only hidden for a minute and comes back at once. Then it is
destroyed. A game destroys it right away, and the user can choose to keep it while no game runs.

While the computer has nothing else to do, the app learns how hard new clips are to make smaller (`forecast.rs`), so that
copying one has little left to do. A game, an export or a download ends this at once.

## Pictures of the screen

`crates/snip` copies the screen before it shows anything, and shows it in one window over all monitors that is drawn by
hand. Nothing of it exists while it is closed: making the window costs less than keeping it. The window never takes the
focus. A keyboard hook, which is there only while it is open, hands it the keys, so no menu closes and no game notices.
Where a game hides or holds the pointer, the movements of the mouse itself are followed instead.

The clipboard comes first, as PNG and as a bitmap. The file, the library and the preview follow. The image editor keeps
the layers of a picture as text and its original file in `images` in the data folder.

A part of the screen can also be recorded. It gets a second recorder without a replay (`record/region.rs`), so the replay
of a game goes on next to it, and the keys for recording, pause and bookmarks mean this recording while it runs. The
thread that shows the frame and the bar owns it: a key, the bar or the recorder itself only say that it is over.

## Editing

A `montage::Project` holds picture tracks and sound tracks. A recording with three sounds becomes one picture clip
and three sound clips with the same `link`. The window owns the project, keeps the history and sends it whole
after every change.

Pictures in the preview are `<video>` elements drawn through WebGL 2. The export decodes with FFmpeg, draws with
`wgpu` and hands the result to an encoder. Effects are GLSL bodies in `crates/montage/shaders`, and only what goes
before them differs. Text is drawn by the window in both cases, because it has the fonts.

Sound is mixed by `crates/studio`, in the preview and in the export. It is also the clock: pictures follow it.

A clip that was only trimmed skips all of this. FFmpeg copies the packets, or converts it in one go on the graphics
card.

## Fitting a size

See `crates/media/src/fit.rs`. Short samples of the clip are encoded in a few sizes and compared with VMAF. That says
which size and frame rate look best at the bitrate that is left. If even the best is below the floor, the answer is how
large the clip would have to be and how many parts would fit.

With NVENC the clip is encoded in parts of a few seconds, each at a fixed level, and what the first ones take decides
the level of the others (`fit/pace.rs`). Most clips keep their size, so the encoding starts while the samples are still
being compared, and is only thrown away if they disagree. Other encoders follow a bitrate, and the result is checked.

`fit::analyse` does all the measuring ahead of time, at the lowest priority. The app keeps the `Analysis` as a small
file, and with it a plan for any size and any cut takes less than a millisecond.
