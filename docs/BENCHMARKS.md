# What recording costs a game

Snapclutch says that it costs a game almost nothing. This page is how we check that, and how you can.

The program that measures is in [`bench`](../bench). It plays a small game of its own, alone and next to each recorder,
and compares. Every number below comes from it, also the ones that do not favour us.

## Results

<!-- results: written by snapclutch-bench report -->

**There are no results yet.** The program is ready, but a measurement needs a computer that does nothing else, and that
run has not been made. Until it has, nobody should quote numbers for Snapclutch from this page.

<!-- end of results -->

## Method

**The game.** A Direct3D 11 program in a borderless window of 1920x1080. It draws clouds over a landscape, 3,200
tumbling boxes in 400 draw calls and a blur. It works on four threads of the processor, sends 1 MB of new texture to the
graphics card in every frame, and plays quiet noise. Every pixel costs the same in every frame, so a frame that
takes longer was held up by something else. The picture moves all the time and has film grain, which is hard to compress.

| Scene | What it is like | What it shows |
| --- | --- | --- |
| full | The graphics card works all the time, 8 ms for a frame, no cap | How many frames per second are lost |
| busy | About 90% busy, capped at 120 FPS | Whether a game with a little room begins to stutter |
| light | About 50% busy, capped at 120 FPS | What recording needs when there is plenty of room |

The load is found once for a graphics card and kept in `loads.json`, so all runs on a computer have the same one. The
shares are meant for a card at its full clock. A card that saves power runs slower and shows higher ones.

**The order.** Game alone, recorder A, game alone, recorder B, and so on, in three rounds. The order of the recorders
changes from round to round. The game starts anew each time, because some recorders leave a library behind in it. After
6 seconds of warm-up, 15 seconds are measured. Then a clip is saved while the game goes on for at least 3 seconds.

**The comparison.** Each run is compared with the game alone right before and right after it, not with an average of
the whole day. The tables show the median of all rounds, with the least and the most. The same comparison is made for the
game alone, as if it had a recorder. That shows how much the computer varies by itself. A recorder whose numbers are within that
cannot be told apart from no recorder, and we do not claim more.

**The game's numbers**

- *Average FPS*: frames divided by time.
- *1% low* and *0.1% low*: the frame rate if all frames were as slow as the slowest 1% or 0.1% are on average. In 15
  seconds at 120 FPS, 0.1% are two frames, so that one jumps around a lot.
- *99th percentile*: 99 of 100 frames were at least this quick.
- *Stutter*: the mean difference between the time of a frame and the one before it.

**The recorder's numbers.** All processes of a recorder count: its window, helpers, web views and services. What NVIDIA,
Steam and others run all the time, recording or not, is also shown separately. The program looks only right before and right after the 15
seconds, so that looking costs the game nothing.

- *Processor*: counted cycles, in percent of one core. The usual times of Windows are guessed from who runs when a clock
  ticks, which is far off for threads that often work for a moment.
- *Really in memory* is private memory that takes up space right now. *Private memory* is all that was reserved, and
  *working set* counts shared memory again for each process.
- *Written* counts everything that goes through files, and also through pipes between processes.
- The shares of the *graphics card* and its memory are Windows' counters, the ones that Task Manager shows. Its *power*
  is from NVIDIA's library and is for the whole card.
- *Windows' own* is what `dwm.exe`, the sound service and the system used more than without the recorder. A recorder can
  look cheap by leaving work to them.

**The recording.** Each frame of the game has a number in it, drawn as black and white blocks. The program reads it back
from every picture of a clip. *Missing* are pictures that should be in the file and are not. *Doubled* are pictures that
show an old frame although the game had a new one. *Unevenness* is how far the steps between pictures are off from the
steps between the same frames in the game. If a clip does not show the game, the run does not count: recording a black
picture is cheap.

**Runs that do not count** are repeated once and listed in the report with their reason: other programs used more than
40% of one core or 1.5% of the graphics card, somebody touched the keyboard or the mouse, the card slowed itself down,
the game was not in front, or the recorder did not use the video encoder.

## The same settings for everybody

1080p, 60 FPS, H.264 on the graphics card, 20 Mbit/s on average, the last 30 seconds, no microphone. Differences that
cannot be avoided:

| Recorder | What is different |
| --- | --- |
| Snapclutch | Records the game and the rest of the system as two tracks, which is its default. Others have one. |
| OBS Studio | Measured twice. *OBS Studio* has the encoder settings that OBS suggests, which look better and cost more. *OBS Studio, light* has the cheapest ones it offers. It captures the game with a library inside of it. |
| Medal | Its settings are the owner's, so they are set by hand. |
| NVIDIA Instant Replay | Keeps the replay on the disk. Some of its processes always run if the NVIDIA App is installed. |
| Xbox Game Bar | The bitrate cannot be set, only a quality. |
| Steam Game Recording | Writes to the disk all the time. It is compared with Steam and its overlay without a recording. |

The quality of the pictures is not compared here. A recorder that costs less may also look worse at the same bitrate.

## Do it yourself

You need Windows 10 or 11, a graphics card that encodes video, a monitor with 1920x1080, Rust and FFmpeg (only to look at the
clips). The power of the card is only known for NVIDIA.

```
cargo build --release -p snapclutch
cargo build --release -p snapclutch-bench
snapclutch-bench run --app target\release\snapclutch.exe --recorders snapclutch,obs,obs-light
```

Snapclutch runs with a data folder of its own, and OBS as a copy with its own settings, so yours are neither read nor changed. Everything goes to
`scratch\bench`: the results as JSON, the report and the charts.

**The computer must be quiet.** Close games, browsers, chats and launchers, and wait until updates and virus scans are
over. Plug in a laptop. Do not touch keyboard and mouse until it is over, and let the monitor stay on. Esc in the game
ends a run early.

`--plan` says how long it takes and what is in the way. Two recorders need about 19 minutes, three about 28, or 19
with `--scenes full,busy`. `--quick` tries everything out in about five.

### Recorders that you start by hand

`medal`, `nvidia`, `gamebar` and `steam` can be named in `--recorders` too. The program never changes their settings and
never starts or ends them. It says what to do and waits for Enter. `--plan` shows the steps for each:

```
snapclutch-bench run --recorders medal --plan
```

Each one takes about 7 minutes and two visits: once to switch it on, once to switch it off. When a yellow bar appears at the
bottom of the game, press the recorder's key for a clip. With `--clips medal=C:\folder\of\clips` that clip is looked at
too. It stays where it is. Steam needs a run of its own, because it only records what it started.

Menus move. If a step does not fit your version, the settings above are what counts.

## Limits

- One game that we wrote, in one resolution, with Direct3D 11. Real games differ, above all those with Direct3D 12 or
  Vulkan, in exclusive full screen, or with an anti-cheat that keeps a recorder's library out.
- One computer. A slower processor or another graphics card gives other numbers.
- Three rounds find differences of a few percent. They do not prove that there is none.
- 15 seconds do not show what happens after hours.
- The processor's cycles count the same whether it runs fast or slow, so they do not say how much power was used.
- We wrote both the program and one of the recorders. That is why the code, the settings and all results are open.
