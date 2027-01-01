# Performance

What the engine costs. The interface has its own figures in [interface-budgets.md](interface-budgets.md).

## GitHub runner, 2026-12-30

Windows Server, 4 threads, no graphics card: the processor also draws the pictures and encodes them. These figures therefore compare two versions of the engine, and do not predict the cost in a game. Measured with `.github/perf.py`, on a desktop of 1024 x 768 at 60 frames per second. Version 0.3.0 is "before".

| Measure | Before | After |
|---|---|---|
| Rollback's own loop, clips as large as the screen, two runs | 0.43 and 0.27 % of a core | 0.08 and 0.16 % of a core |
| Pictures made in time, clips smaller than the screen, average of three runs | 22 % | 52 % |
| Pictures made in time, every core kept busy by other programs, average of three runs | 67 % | 78 % |
| Speed taken from those other programs, average of three runs | 18.4 % | 23.1 % |

Since 2027-01-01 the loop looks at the screen two to four times per second instead of ten: 0 and 0.08 % of a core, for 0 to 0.20 % in the four runs before. One tick of Windows's own clock makes 0.04 %, so there is nothing left to measure.

The second and third lines are low because the processor does the work of a graphics card. The last line goes up for the same reason: more pictures in time are more pictures to draw and encode, on the processor here.

| Buffer of 5 minutes, 17 minutes in a row, clips in 960 x 720 | |
|---|---|
| Memory | 178 MB after 1 minute, 194 MB from the 9th to the 17th |
| Saving 5 minutes, three times | 0.8 to 0.9 s, for 7 to 8 MB |
| Pictures refused by the encoder | None |

The picture was nearly still, so the buffer was light. A game fills it more: the engine keeps it under a quarter of the PC's memory.

## Gaming PC, 2027-01-01

Ryzen 7 9850X3D, RTX 4080 SUPER (driver 621.47), 32 GB, 2560 x 1440 at 480 Hz, also shown on a TV by Windows. Version 0.4.0. The game is `engine/examples/bench_game.rs`, a scene that always repeats and times itself: no real game and no PresentMon. Its latency goes from the start of a frame to its end on the graphics card, without the screen. Each line is the average of three runs of 20 seconds, in turn, within one session.

### Cost in a game, clips in 1080p at 60 frames per second, AV1

| Borderless, 2560 x 1440 | Frames per second | 1% low | Latency | CPU |
|---|---|---|---|---|
| Graphics card at its limit, alone | 182.2 | 120.9 | 10.74 ms | |
| With Rollback | 162.8 (-10.6 %) | 146.8 | 11.80 ms | 0.57 % |
| With the OBS 33.0.1 Replay Buffer, same settings | 163.0 (-10.5 %) | 147.3 | 11.79 ms | 0.47 % |
| Processor at its limit, alone | 434.3 | 392.3 | 3.31 ms | |
| With Rollback | 419.9 (-3.3 %) | 378.8 | 3.39 ms | 0.54 % |
| With the OBS 33.0.1 Replay Buffer, same settings | 420.1 (-3.3 %) | 387.9 | 3.39 ms | 0.48 % |

Rollback costs the same as OBS. The target of 3 % is missed, by far when the graphics card is at its limit.

| Exclusive fullscreen, 1920 x 1080, game capture | Frames per second | 1% low | Latency |
|---|---|---|---|
| Alone | 348.5 | 336.9 | 5.73 ms |
| With Rollback | 308.6 (-11.5 %) | 172.9 | 6.43 ms |
| With Rollback, screen capture never at rest | 311.9 (-10.5 %) | 175.7 | 6.36 ms |

No picture was late in either of the last two: resting the screen capture brings nothing that this PC can measure.

### Codecs and frame rates

One run of 12 seconds each, next to a game at 870 frames per second without a limit. "Repeated" is what the clip shows, read from the time drawn in each picture. No picture was late.

| Clips | AV1 | HEVC | H.264 |
|---|---|---|---|
| 1080p, 60 | 26 Mbit/s, 1.0 % repeated | 21 Mbit/s, 1.2 % | 21 Mbit/s, 1.2 % |
| 1080p, 120 | 47 Mbit/s, 1.4 % | 38 Mbit/s, 0.7 % | 37 Mbit/s, 0.4 % |
| 1440p, 60 | 44 Mbit/s, 1.2 % | 36 Mbit/s, 0.8 % | |
| 1440p, 120 | 81 Mbit/s, 1.4 % | 64 Mbit/s, 0.6 % | |

Rollback stops at 120. Above, clips get heavy for little, or the encoder does not follow: in 1080p at 240, 5 to 13 % of the pictures are repeated, and 46 to 71 % are refused in 1080p at 480 and in 1440p at 240.

When the encoder refuses pictures, Rollback lowers the rate after 20 seconds. The new buffer then took 19 to 24 seconds to start, three times out of three, because OBS first encoded all that was late. It is now told to drop it: the buffer starts again within a second, tried twice, in H.264 and in AV1.

### Behavior

| Test | Result |
|---|---|
| Exclusive fullscreen | Detected 5 seconds after the screen capture goes empty. Game capture works 1 to 3 seconds later |
| 1280 x 960 and 1920 x 1080 games on this desktop | Clip in 1920 x 1080, without bars, same buffer |
| F8 and Ctrl+Shift+F9 in exclusive fullscreen | Clip saved |
| 5 minute clip | Sound 5.4 ms after the picture, at the start as at the end |
| Saving 5 minutes, 465 MB | 1.7 s |
| Estimate after 5 minutes | 465.1 MB, for 464.8 MB |
| HDR10 clips, AV1 and HEVC, with `--assume-hdr` | White at 199.3 nits for 200, pure colors within 1 nit |
| 30 minutes with a 5 minute buffer, game at 240 frames per second | No picture lost, 0.56 % of the CPU, 1390 MB after 5 minutes and 1401 MB after 20, for clips of 890 MB |
| Six clips of 5 minutes during that time | Saved in 2.1 to 2.8 s |

**Frozen pictures in exclusive fullscreen, not explained.** With a game in 2560 x 1440 that keeps the graphics card at its limit, while Windows showed the same picture on a TV. 15 starts each:

| | Good | 22 to 41 % of repeated pictures | Frozen |
|---|---|---|---|
| Rollback | 8 | 4 | 3 |
| OBS Studio 33.0.1, game capture alone | 7 | 8 | 0 |

The same test, later the same day, without the TV: 24 good starts out of 24, 6 of them as shipped and 18 with other settings of the capture, and the game itself ran at about 580 frames per second instead of 350 to 405. The TV is thus the likely cause, but it was not plugged back to prove it, and nothing was changed in Rollback for it at the time.

Since then, a capture stuck on one picture is noticed and replaced by the game capture, which never froze above (`engine/src/frozen.rs`). Only its parts are tested: no test machine can show a game in exclusive fullscreen on two screens, and nobody tried it on this PC again. The repeated pictures, which OBS has as well, remain.

### A graphics card with nothing left

OBS asks Windows for a higher priority on the graphics card, which only administrators get. Rollback runs without it. In a window without borders, clips in 1080p at 60, with the hardware scheduling of Windows on:

| The game runs at | Pictures late | Refused by the encoder |
|---|---|---|
| 84 frames per second, one run | 0 | 0 |
| 27 frames per second, 6 runs | 0 | 0 |
| 18 frames per second, 4 runs | 0 | 46 to 47 %, and nothing was saved within 4 seconds |
| 13 frames per second, 6 runs | 0 | 42 to 44 %, and nothing was saved within 4 seconds |

The highest priority open to everyone, tried in half of these runs except the first, changed nothing: Rollback does not ask for it. An administrator's was not tried.

## Not measured

- Real games, and the latency up to the screen. `engine/measure.ps1` does both, through PresentMon.
- A screen in HDR.
- A busy graphics card without the hardware scheduling of Windows, or as an administrator.
- AMD and Intel encoders, and the picture quality of any graphics card's encoder.
- The shortcut while a program run as administrator is in front.
- An evening of 4 hours: 30 minutes only.
