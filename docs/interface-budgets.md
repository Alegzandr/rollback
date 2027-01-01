# Interface budgets

Measured by `ui/scripts/budgets.mjs`, which drives the packaged interface like a player would. Memory adds up every Electron process. The limits are in the Budget column: when one is exceeded, write down the measure and its cause, never raise it in silence.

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

## Gaming PC, 2027-01-01

Ryzen 7 9850X3D, RTX 4080 SUPER, with clips recorded by Rollback in 2560 x 1440 at 120 frames per second. The last of two runs, which agree, except for keeping a moment, measured once.

| Measure | AV1 | HEVC | Budget |
|---|---|---|---|
| JavaScript loaded at startup, compressed | 85 KB | 85 KB | 200 KB |
| Launch to visible gallery | 301 ms | 305 ms | 1000 ms |
| CPU, window open and idle | 0 % | 0 % | 0.5 % |
| Total RAM, gallery open | 100 MB | 101 MB | 250 MB |
| Opening the last clip, ready to trim | 179 ms | 140 ms | 1500 ms |
| Frame shown after seeking in the video | 97 ms | 69 ms | 100 ms |
| Dragging a handle: images that came late | **8.8 %** | 1.7 % | 5 % |
| Gap between the two sounds | 0 ms | 10 ms | 40 ms |
| Total RAM, re-cut in progress | **548 MB** | **582 MB** | 450 MB |
| Keeping a moment | **2861 ms** | 851 ms | 2000 ms |
| Closing the window, until its last process ends | 129 ms | 88 ms | 1000 ms |
| Processes, window closed | 0 | 0 | 0 |

In bold, what exceeds its budget.

### After the fixes of the same day

Generated clips this time, full of noise, which is the hardest to decode: 81 Mbit/s in AV1 and 64 in HEVC in 2560 x 1440 at 120 frames per second, 26 in AV1 in 1920 x 1080 at 60, the default settings. They cannot be compared line by line with the recordings above. One run each.

| Measure | AV1, 1440p120 | HEVC, 1440p120 | AV1, 1080p60 | Budget |
|---|---|---|---|---|
| Opening the last clip, ready to trim | 848 ms | 430 ms | 394 ms | 1500 ms |
| Frame shown after seeking in the video | **331 ms** | **135 ms** | **110 ms** | 100 ms |
| Dragging a handle: images that came late | **11 %** | 0.9 % | **7.3 %** | 5 % |
| Total RAM, re-cut in progress | **559 MB** | **590 MB** | 426 MB | 450 MB |
| Keeping a moment | 861 ms | 854 ms | 852 ms | 2000 ms |

The other lines hold as above. Keeping a moment took 5386 ms with the first of these clips: FFmpeg decoded 234 pictures to make the thumbnail, and now decodes the key frame only.

Still over: dragging in AV1, where each new picture of the video holds the composition of Windows for about 20 ms, 10 refreshes of this 480 Hz screen, and the memory of the heaviest clips, which Chromium keeps for the video. Its switches change neither. Since then, dragging leaves the window four times as long to itself as a new picture held it, 150 ms at most, and PCs without that hold are not slowed down: not measured on this PC again. The memory did not move, whatever the parts in which the file is read or how much is loaded in advance: on Linux, both stay within the noise. The window now closes when a game comes to the front, so none of that memory is taken from a game.
