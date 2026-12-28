# Recording on Windows: what was measured

Measured on **27 December 2026** on one computer: Windows 11, AMD Ryzen 7 5800X, NVIDIA GeForce RTX 3070, monitor without HDR. The computer was busy with other work and **Medal was running and recording too**, so the numbers are higher than on a quiet computer and differ by some tenths between runs. The game was `examples/moving.rs`, a window that draws 180 pictures per second. The numbers come from `examples/record.rs --measure`: memory of the own process from Windows, shares of the graphics card from its performance counters.

**Two ways to count processor time.** Windows' usual times are guessed from who runs when the clock ticks. For a thread that wakes up often and works shortly that is far off: the thread for the pictures showed 3.9 % by ticks, and by counted cycles about 2 %. Tables marked "ticks" were measured before this was noticed. They compare two ways under the same conditions, but the values themselves are too high.

AMD and Intel cards, HDR monitors, exclusive full screen and Windows 10 were not available. Nothing here says anything about them.

## Getting pictures

| Monitor, 60 pictures per second | Processor (ticks), two runs |
|---|---|
| Windows Graphics Capture | 0.69 % and 1.04 % of a core |
| Desktop duplication | 2.08 % and 1.74 % of a core |

Graphics Capture is used for windows and monitors. Duplication is only used for a window in exclusive full screen, which Graphics Capture cannot see.

A game that runs faster than the recording is not copied for every picture. As long as all buffers of the capture pool are taken, Windows copies nothing, so the recorder keeps its picture until the next one is due.

## Scaling and colours

| 1080p picture to NV12 | Processor | Graphics card |
|---|---|---|
| One shader (scale, crop, bars, HDR, mouse pointer) | 5 µs | 52 µs |
| Video processor of Direct3D 11 | 62 µs or more | not measured |

From 1440p to 1080p the shader needs 84 µs.

## Encoder

Media Foundation against NVIDIA's own interface (NVENC), H.264, 1080p, 60 pictures per second. Quality is VMAF of a synthetic scene of our own, so only the differences mean something.

| | 20 Mbit/s | 8 Mbit/s |
|---|---|---|
| Media Foundation | 96.66 | 86.49 |
| NVENC P4 without adaptive quantisation | 96.76 | 86.33 |
| NVENC P4 with it | 96.26 | 85.28 |
| NVENC P1 | 95.79 | |
| NVENC P4, two passes | 95.98 | |
| NVENC P4, two B-frames | 94.47 | |
| Media Foundation, HEVC | | 87.32 |

| Recording without sound | Processor (ticks) | Shader part of the card | Private memory |
|---|---|---|---|
| Media Foundation | 3.9 % of a core | 0.05 % | 148 MB with a replay of 41 MB |
| NVENC with adaptive quantisation | 5.5 % of a core | 7.1 % | not comparable |

The direct way was neither better nor cheaper, so it was removed, and all cards share one way. The code is in the history at `3f9621f`.

B-frames are off: they took memory (205 MB instead of 121 MB) and did not improve this scene.

## Memory

A Direct3D 11 device with the NVIDIA driver alone reserves about 46 MB of private memory, 8 MB of which are really in memory. With the encoder it is 108 MB and 21 MB. The goal of 25 MB of private memory besides the replay can therefore only be reached for the part that is really in memory.

## Sound

- Capturing the sound of one program keeps only 30 ms, whatever is asked for. Looking every 30 ms loses nothing, every 50 ms loses 40 % and every 100 ms loses 70 %. The recorder looks every 15 ms, or every 100 ms if only a microphone is recorded.
- Windows' AAC encoder adds no delay: a click comes out at the exact sample at which it went in.
- **Sound of single programs slides by up to 30 ms.** Windows stamps it by counting samples and not with the clock, while the sound card here ran 0.01 % faster or slower than the clock (64 ms in 10.5 minutes). A buffer inside of Windows takes up the difference, and about every five minutes it starts over with a jump of 30 ms. Nothing that Windows tells shows how full it is, so it cannot be corrected. In a recording of 10 minutes all 603 test tones were between 19 ms too early and 12 ms too late against the picture. Microphones have real times, and there the recorder corrects such a drift.
- Encoding costs about 1.1 % of a core per track that is not silent, by cycles too. Silent tracks use ready-made silent packets, which cost nothing and need 2 kbit/s instead of 160.

## Everything together

1080p, 60 pictures per second, 20 Mbit/s, H.264, a game with 180 pictures per second and three tracks that all had sound, by cycles:

| | Processor |
|---|---|
| Pictures (own thread) | 2.6 % of a core |
| Sound (own thread, nearly all of it Windows' AAC encoder) | 2.8 % |
| Threads of the driver and of Media Foundation | about 1.7 % |
| Together | about 7 % of a core |

Per picture, 580,000 cycles go into handing it to the encoder, 260,000 into taking the result and 180,000 into drawing. The first two are nearly only calls into Media Foundation with NVIDIA's encoder behind it, and they alone are more than 1 % of a core. The goal of less than 1 % is therefore not reached, and no way to it was found.

The process used 0.04 % of the shader part of the card and 10 % of its video encoder, and 185 MB of private memory with a replay of 46 MB (95 MB really in memory).

A second recorder for a region at the same time costs about as much again for its sound, and less for its pictures.

## Priority on the graphics card

A game that takes the whole card (97 % busy), pictures per second of the game in three runs of 9 seconds, and how evenly the recording got its pictures in two more:

| Priority of the process and of its device | Game | Distance between recorded pictures, deviation | Longest gap |
|---|---|---|---|
| no recorder | 226, 206, 213 | | |
| normal, 0 | 217, 197, 207 | 3.9 ms and 86 ms | 39 ms and 1678 ms |
| normal, 7 | 207, 202, 195 | not measured | |
| above normal, 7 | 219, 180, 209 | not measured | |
| high, 7 | 215, 200, 219 | 1.2 ms and 1.5 ms | 22 ms |

The differences for the game are smaller than those between runs. Only the recording suffers from a low priority, so high is used.

## Starting

| | |
|---|---|
| Making the Direct3D device, mostly loading the driver | 240 to 290 ms |
| Opening the encoder and proving that it works | 140 to 220 ms |
| Finding the target | 15 ms |
| Starting Graphics Capture | 35 ms |
| All until `start` returns | 320 to 580 ms, and 216 ms for a second recorder |
| From `start_recording` to the first picture in the file | 5 to 14 ms |

Loading the encoder on another thread meanwhile saved about 30 ms of about 500, less than runs differ, so it is not done.

A screenshot of a 1080p game takes 17 to 22 ms until the file is written.
