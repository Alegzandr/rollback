# Budgets

Written by `ui/scripts/budgets.mjs`, which drives the packaged interface like a player would. Limits: `BRIEF-step-2-interface.md`.

## GitHub runner, 2026-12-29

Windows Server, 4 threads, no graphics card: the picture is decoded and drawn by the processor, which takes more time and memory than on a gaming PC. 60 clips over 30 days.

| Measure | Result | Budget | |
|---|---|---|---|
| JavaScript loaded at startup, compressed | 84 KB | 200 KB | Held |
| Launch to visible gallery | 378 ms | 1000 ms | Held |
| CPU, window open and idle | 0.1 % | 0.5 % | Held |
| Total RAM, gallery open | 78 MB | 250 MB | Held |
| Opening the last clip, ready to trim | 142 ms | 1500 ms | Held |
| Frame shown after seeking in the video | 74 ms | 100 ms | Held |
| Dragging a handle: images that came late | 0 % | 5 % | Held |
| Gap between the two sounds | 4.4 ms | 40 ms | Held |
| Total RAM, re-cut in progress | 417 MB | 450 MB | Held |
| Keeping a moment | 961 ms | 2000 ms | Held |
| Closing the window, until its last process ends | 87 ms | 1000 ms | Held |
| Processes, window closed | 0  | 0  | Held |

Still to be measured on a PC with a graphics card, with clips made by Rollback itself: AV1 and HEVC, 2560 x 1440 at 120 frames per second.
