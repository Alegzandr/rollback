# Results

What Rollback's engine costs. The interface has its own figures in `BUDGETS.md`.

## GitHub runner, 2026-12-30

Windows Server, 4 threads, no graphics card: the processor also draws the pictures and encodes them. These figures therefore compare two versions of the engine, and do not predict the cost in a game. Measured with `.github/perf.py`, on a desktop of 1024 x 768 at 60 frames per second. Version 0.3.0 is "before".

| Measure | Before | After |
|---|---|---|
| Rollback's own loop, clips as large as the screen, two runs | 0.43 and 0.27 % of a core | 0.08 and 0.16 % of a core |
| Pictures made in time, clips smaller than the screen, average of three runs | 22 % | 52 % |
| Pictures made in time, every core kept busy by other programs, average of three runs | 67 % | 78 % |
| Speed taken from those other programs, average of three runs | 18.4 % | 23.1 % |

The second and third lines are low because the processor does the work of a graphics card. The last line goes up for the same reason: more pictures in time are more pictures to draw and encode, on the processor here.

| Buffer of 5 minutes, 17 minutes in a row, clips in 960 x 720 | |
|---|---|
| Memory | 178 MB after 1 minute, 194 MB from the 9th to the 17th |
| Saving 5 minutes, three times | 0.8 to 0.9 s, for 7 to 8 MB |
| Pictures refused by the encoder | None |

The picture was nearly still, so the buffer was light. A game fills it more: the engine keeps it under a quarter of the PC's memory.

## Not measured

- Frames per second and latency in a game, with and without Rollback. This takes a real graphics card: `engine/measure.ps1` does it.
- The screen capture that rests while the game capture films a game in exclusive fullscreen. Its behavior is tested, its effect on late pictures is not: no runner has a screen that a game can take away.
- AV1, HEVC and H.264 on a graphics card, and rates above 60 frames per second.
