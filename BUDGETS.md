# Budgets

Written by `ui/scripts/budgets.mjs`, which drives the packaged interface like a player would. Limits: `BRIEF-step-2-interface.md`.

## GitHub runner, 2026-12-28

Windows Server, 4 threads, no graphics card: the picture is decoded and drawn by the processor, which takes more time and memory than on a gaming PC. 120 clips over 60 days.

| Measure | Result | Budget | |
|---|---|---|---|
| JavaScript loaded at startup, compressed | 81 KB | 200 KB | Held |
| Launch to visible gallery | 434 ms | 1000 ms | Held |
| CPU, window open and idle | 0.5 % | 0.5 % | Held |
| Total RAM, gallery open | 170 MB | 250 MB | Held |
| Opening the last clip, ready to trim | 134 ms | 1500 ms | Held |
| Frame shown after seeking in the video | 70 ms | 100 ms | Held |
| Dragging a handle: images that came late | 0 % | 5 % | Held |
| Gap between the two sounds | 6.1 ms | 40 ms | Held |
| Total RAM, re-cut in progress | 363 MB | 450 MB | Held |
| Closing the window, until its last process ends | 156 ms | 1000 ms | Held |
| Processes, window closed | 0  | 0  | Held |

Still to be measured on a PC with a graphics card, with clips made by Rollback itself: AV1 and HEVC, 2560 x 1440 at 120 frames per second.
