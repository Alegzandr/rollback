# Recording

How the engine films the screen, and why it does so. The code is in [`engine`](../engine/README.md), the figures in [performance.md](performance.md).

It keeps the last minutes of the primary screen in memory. F8 writes them to an MP4: track 1 holds the PC sound in stereo, track 2 the microphone in mono. Nothing touches the disk before that, unless the settings put the buffer there.

## Buffer

- It uses a quarter of the PC's memory at most, and then drops its oldest seconds first.
- It goes on while a clip is written. It starts again from empty when the desktop's resolution, the length, the size or the frame rate changes.
- Clips are hybrid MP4: written in pieces, so that a file cut halfway still plays, then turned into a regular MP4.
- 5 GB always stay free on the disk. A clip that would go below is not written.

### On the disk

An advanced setting, off at first, keeps the last minutes on the disk of Windows, for clips that are longer or sharper than the memory allows.

- OBS's buffer only holds memory. It keeps 4 seconds, which runs the encoders, and Rollback copies each packet to files of 256 MB in `%LOCALAPPDATA%\Rollback\buffer`. A clip is written by the same program of OBS as the others, so both kinds of buffer give the same files.
- A thread of its own writes one second at a time: a slow disk never holds the video back. What waits for the disk stays in memory, and a clip can be saved from there.
- It takes half of the free space at most, past the 5 GB, because a clip takes as much again when it is saved.
- The disk is full, or more than 512 MB wait for it: the buffer starts again in memory, and the settings say so. Turning the setting off and on tries the disk again.
- Windows deletes the files with the program that holds them, even one ended by force. What a power cut leaves goes at the next start.
- The disk writes as long as Rollback records, about 21 GB per hour in 1080p at 60 frames per second and 140 GB in 4K at 120, by the same guess. This wears an SSD, which is why it is a choice and not the default.

## Sound

- Both tracks follow the devices of Windows, unless the settings name one. While a chosen device is unplugged, the one of Windows takes over, and the buffer goes on.
- Rollback's own sounds stay out of clips. While one plays, for less than two seconds, the PC sound comes from a capture that leaves Rollback out. Windows only offers it for all outputs at once, so it does not serve the rest of the time: programs that pass the sound from one output to another would double it.
- The settings choose how loud these sounds are, 25% at first, about a quarter as loud as the files. The engine plays the preview too, so it stays out of clips like the others.
- A microphone near loudspeakers still hears them.

## Codec and frame rate

- Rollback tries AV1, then HEVC, then H.264, on the GPU that drives the screen, then on another one, and keeps the first encoder that really gives a picture. The CPU is the last resort, at 75 frames per second at most.
- Clips are in 1080p at 60 frames per second unless the settings ask for something else. They are never larger than the desktop, nor faster than the screen or than 120 frames per second, and always keep the shape of the desktop: 3440 x 1440 gives 2580 x 1080.
- When the encoder refuses more than 5% of the frames for 20 seconds, the frame rate goes down one step and the buffer starts again. The log says so.

## Quality and weight

Clips keep a constant quality: a calm scene weighs little, a busy one more. The value is the lightest that keeps at least 98 out of 100 on average, on VMAF, Netflix's measure of what the eye sees. Three seconds of three recordings of real games, in 1080p at 60 frames per second, encoded by the CPU at a constant value and with one key frame per second:

| Setting | Marvel Rivals, fight 1 | Marvel Rivals, fight 2 | Overwatch 2 |
|---|---|---|---|
| AV1 20, before | 217 Mbit/s, 99.0 | 173 Mbit/s, 99.1 | 55 Mbit/s, 100 |
| **AV1 28** | 152 Mbit/s, 98.3 | 122 Mbit/s, 98.6 | 34 Mbit/s, 99.9 |
| AV1 35 | 99 Mbit/s, 95.3 | 80 Mbit/s, 96.4 | 20 Mbit/s, 98.3 |
| HEVC 20, before | 214 Mbit/s, 99.0 | 172 Mbit/s, 99.1 | 55 Mbit/s, 100 |
| **HEVC 25** | 140 Mbit/s, 98.3 | 114 Mbit/s, 98.5 | 31 Mbit/s, 100 |
| HEVC 29 | 92 Mbit/s, 95.8 | 75 Mbit/s, 96.4 | 19 Mbit/s, 98.9 |
| H.264 20, before | 198 Mbit/s, 99.1 | 159 Mbit/s, 99.1 | 56 Mbit/s, 100 |
| **H.264 25** | 134 Mbit/s, 98.5 | 108 Mbit/s, 98.6 | 34 Mbit/s, 99.9 |
| H.264 29 | 88 Mbit/s, 95.8 | 72 Mbit/s, 96.5 | 21 Mbit/s, 98.0 |

- Clips weigh 30 to 43% less than with the value of before, for a point of quality at most. Below, quality falls faster than weight.
- One key frame per second, which lets the user cut anywhere, costs 1% at most against one every three seconds.
- On NVIDIA cards, the encoder aims at this quality, moves bits to where the eye looks, and never goes over 100 Mbit/s in 1080p at 60 frames per second. AMD and Intel cards use the constant value as it is.
- Not measured: the encoders of graphics cards. The value sets how much detail is lost in any encoder, so the quality should be close, but the weight depends on the card.

## HDR

When Windows shows the primary screen in HDR, clips are in HDR10 (PQ, BT.2020, 10 bits), and ordinary programs keep the brightness set in Windows. This takes AV1 or HEVC: with H.264 alone, OBS converts the picture to SDR, where white stays white. Turning HDR on or off starts the buffer again.

## What the settings offer

A frame rate or a resolution is on offer when the screen and the encoder can do it, and when two minutes of it fit in the buffer, by the cautious guess below. With 8 GB of memory, 4K stops at 30 frames per second. With 32 GB, it goes up to 120. A resolution that only fits with fewer frames lowers the frame rate next to it. `ui/src/renderer/reach.ts` decides.

## Estimates

Rollback measures what clips weigh, from the buffer: the average size of a clip, the memory for the chosen length and the longest possible length. The last two come from the busiest scene so far, so that a quiet desktop does not promise too much. During the first 30 seconds, a deliberately high guess stands in.

## Shortcut

Windows itself watches for the shortcut, so it works in fullscreen. While another program uses it, Rollback says so in the log with a failure sound, and takes it back once it is free. F12 is reserved by Windows.

Not verified: the shortcut while a program run as administrator is in front. The CI cannot tell, as Windows also ignores the keys that a test sends across these levels.

## Games at another resolution

Clips always show the whole desktop. A game that runs at another resolution is stretched to it, as on the screen. On an ultrawide desktop it gets black bars instead.

## Next to the clock

The engine has no window and no console, only an icon: a double click opens the interface, a right click offers Open and Quit, in French or English like Windows. Without the interface next to the engine, as in a build of the engine alone, Open shows the folder of the clips. Update joins them only while a downloaded update waits, and applies it. Starting Rollback twice opens the interface of the first one.

## When things go wrong

- The capture stops while the session is locked or the PC sleeps, then starts again with an empty buffer.
- It follows the primary screen when one is plugged, unplugged or changed, and waits for one when there is none.
- When the buffer stops, a driver that restarts for example, it starts again with the same encoder three times before trying another one, more and more slowly. If it worked before and does not come back, or if another GPU drives the screen, a new process takes over.
- `engine.previous.log` and `obs.previous.log` hold the logs of the start before.

## Exclusive fullscreen

Since Windows 11 24H2, a game in true exclusive fullscreen ("Hardware: Legacy Flip" in PresentMon) hides from every screen capture. When such a game leaves the DXGI capture empty for 5 seconds, Rollback adds OBS's game capture on top of the screen, for that game only, and removes it when the game leaves. Every other game is filmed through the screen, and nothing is loaded in it.

- Windows may also give the capture one picture, then nothing more: every clip would show it. When the picture stands still for 5 seconds while Windows says that a program took the whole screen, Rollback asks for the screen again. A capture that works gives the same picture. One that gives another picture, which then stands still too, twice in a row, missed what the game did: it is dead, and the game capture takes over, 10 seconds after the picture froze. A game that merely stands still costs its clip a picture or two per check, and is left alone twice as long after each.
- Game capture loads OBS's signed hook in the game. When the game does not load it at the first try, or gives no picture after 10 seconds, Rollback removes it and never tries that game again until it restarts. OBS alone would try every few seconds. Programs listed in [`engine/no-game-capture.txt`](../engine/no-game-capture.txt) are never entered: add a line there to exclude one. The website publishes that file from `main`, and installed copies read it when they start, then every 6 hours. What they read only adds to the list they were built with.
- A fullscreen program can ask Windows to hide it from captures, and Valorant sometimes does. The screen then shows what is behind it. Rollback does not work around it: it says so in the log, and plays the failure sound when a clip is saved.
- While the game capture works, the screen capture rests: OBS would ask Windows for the screen every 3 seconds, for nothing.
- Vulkan games in exclusive fullscreen are not covered: OBS's Vulkan hook has to be registered in Windows, where every Vulkan game would load it.
