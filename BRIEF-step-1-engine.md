# Rollback, step 1: clipping engine

Name: Rollback. The repository is `rollback`, the engine is `Rollback.exe` and the interface is `Rollback-UI.exe`.

## Goal

A Windows executable in Rust, with no interface, that always keeps the last few minutes of the screen in memory. A keyboard shortcut saves them to a file.

It must work on the desktop and in any game, from the first launch, with no scene for the user to set up and without OBS installed. Good defaults come first: Rollback picks them for this PC instead of asking the user. Nothing is asked at first launch, and Rollback must be right for most players without ever opening the settings. Only choices that are useful to a player can be changed. Technical choices, such as the codec and HDR, are made by Rollback and are not offered as settings.

This step is there to validate the capture and how light it is. Nothing else.

## Out of scope

Interface, gallery, trimming, sharing, automatic cleanup, installer, game detection other than noticing exclusive fullscreen.

## Stack

- Rust, Windows 11 only
- `libobs-rs` (https://github.com/libobs-rs/libobs-rs), pinned to an exact commit because its API is unstable
- OBS version pinned too, fetched with the `libobs-rs` tools
- All code that touches libobs stays in a single module, so that it can be replaced

Before coding, read the examples in the repository and check the real API names. Do not make anything up.

## Settings

One `config.toml` file, created with the default values and reloaded live. The future interface will only edit this file.

| Setting | Default | Other values |
|---|---|---|
| Shortcut | F8 | Single key, or combination with Ctrl, Alt, Shift, Win |
| Clip length | 5 min, or less if the RAM limit does not allow it | From 15 s to the maximum the RAM allows |
| Resolution | Native | Any lower resolution |
| Frames per second | Auto | Any value up to the screen refresh rate |

For the frame rate, the codec and HDR, log what was chosen and why.

## Behavior

### Video
- Capture the main screen, with no injection, for the desktop and for every game that allows it.
- Exception: since Windows 11 24H2, a game in true exclusive fullscreen hides from every screen capture. For such a game only, and only once the screen capture is confirmed empty, add OBS's game capture on top of the screen, then remove it when the game leaves. It is automatic, with no setting.
- Never use the game capture in CS2 or in games known to refuse it. The list is a text file in the repository, with a source for each entry. These games stay on the screen capture.
- Test both OBS screen capture methods, DXGI and Windows Graphics Capture, then keep the better one based on measurements. Kept: DXGI. Both recorded 600 frames without a late or skipped one, but behind an exclusive game WGC freezes without a sign, while DXGI gives nothing, which can be detected.
- Native resolution, no cap.
- No frame rate cap other than the screen refresh rate and what the encoder can really sustain.
- In "Auto", take the largest whole divisor of the screen refresh rate that does not exceed 120. Examples: 60 Hz gives 60, 144 Hz gives 72, 240 and 480 Hz give 120.

### Stretched 4:3
Players often run a game in 4:3 stretched over a 16:9 screen. Their clip must look like what they saw.

- Always automatic, with no setting. The captured picture is never re-encoded for this.
- If the active mode is 4:3, the screen is 16:9 and Windows reports a stretched scaling, mark the clip as displayed in 16:9. The MP4 carries the display format, the pixels stay as captured.
- If Windows reports black bars or a centered picture, leave the clip as is.
- If the stretch cannot be detected, for example when the monitor does it itself, leave the clip as is and mark it as uncertain. The interface lets the user correct it.
- Never stretch on an ultrawide screen, even for a 16:9 game.
- For each clip, record the captured size, the native format of the screen, and the display format chosen with its reason: stretched, as is or uncertain.
- To be checked on a real PC: what Windows reports for the scaling, for each graphics card brand.

### HDR
- Always automatic, with no setting. If HDR is on in Windows and the encoder supports 10-bit, record in HDR10 with the right metadata.
- H.264 and CPU encoding: always SDR, with a proper color conversion.
- The HDR file is never modified. Conversion to SDR will happen on demand, in a later step. Check now that an HDR clip converts correctly with FFmpeg.
- If HDR is turned on or off along the way, restart the buffer in the right format.

### Encoding
- The codec is always chosen automatically, with no setting: use the first hardware encoder that works (NVENC, AMF or Quick Sync), in this order: AV1, HEVC, H.264.
- Do not rely on a list of card models. At startup, really encode a few frames with the requested settings, then move on to the next codec if it fails or cannot keep up.
- If no codec keeps up, lower the frame rate before the resolution, and log it.
- Remember the result, and run the test again if the card, the driver, the screen or the settings change.
- With two graphics cards, use the one that drives the captured screen.
- Fall back to the CPU (x264, fast preset) only if no hardware encoder works. In that case, start from 1080p at 60 frames per second, because the impact in game is high.
- Constant, high quality, no fixed bitrate. The clip must be good enough to keep as is, without re-encoding.
- Tune quality separately for each codec, to get an equivalent visual result.
- One keyframe per second, to make trimming easier later.

### Audio
- Track 1: PC sound, stereo.
- Track 2: default microphone, forced to mono and centered.
- Follow the Windows default devices, even when they change along the way.
- With no microphone plugged in, carry on with track 1.

### Buffer
- In RAM only. Nothing is written to disk before the shortcut is pressed.
- Safety limit: a quarter of the PC's RAM. When it is reached, the oldest frames go first.
- Continuously measure the real bitrate and expose these estimates, in a status file or a local API:
  - RAM used for the chosen length
  - maximum length possible on this PC
  - average size of a clip
- Before any measurement, give a cautious estimate based on resolution, frame rate and codec.

### Saving
- Global shortcut that works in full screen and when a game runs as administrator.
- If the shortcut is already taken by another application, report it. Do not fail silently.
- A sound confirms that the file is really written, a different sound signals a failure.
- Nothing displayed over the game: no overlay, no popup, no Windows notification.
- The buffer keeps running during and after the save.
- Always keep 5 GB free on the disk. If the clip would go below, do not write it and play the failure sound. Saving works again by itself as soon as there is room.
- MP4 file in a `Rollback` folder inside the Windows Videos folder, named `YYYY-MM-DD_HH-MM-SS_application.mp4`, with the name of the foreground application.
- Hybrid MP4, so that a crash or power cut during the write leaves a readable file. OBS's own hybrid MP4 output cannot save the replay buffer, which goes through FFmpeg, so use FFmpeg's `movflags=hybrid_fragmented` through the buffer's `muxer_settings`. If it does not survive a cut in the middle of a real save, record in MKV and export in MP4.

### Robustness
- Recover on its own after sleep, a resolution change, an unplugged screen or a graphics driver restart.
- Pause the capture while the Windows session is locked.
- Tray icon handled by the Rust engine, with three actions: Pause, Open folder, Quit. Labels in English and French, following the Windows language: French if Windows is in French, English otherwise.
- Logs in a file, in English.

## Contract with the future interface

- The engine never depends on the interface. It starts, records and saves without it.
- The Electron interface will be a separate process, launched from the tray icon. Closing the window will quit every Electron process. Nothing will stay in the background.

## Success criteria

| Test | Expected |
|---|---|
| First launch | The buffer runs without asking anything |
| Desktop, Valorant, Apex, osu!, CS2 | Correct clip, with no launch option for CS2 |
| Exclusive full screen and borderless window | No black or frozen picture, except in exclusive full screen for games that refuse the game capture |
| Single key and combination shortcuts | Work in every game tested |
| Save | Confirmation sound in under 3 seconds, nothing on screen |
| 5 minute clip | Sound and picture in sync from start to end |
| Audio tracks | Two separate tracks, microphone mono and centered |
| 4:3 stretched over 16:9 | Clip displayed in 16:9, without re-encoding |
| Ultrawide screen | Never stretched |
| HDR | Faithful colors on an HDR screen, SDR version neither gray nor blown out |
| FPS loss in game, at 60 frames per second | No more than the OBS Replay Buffer in the same conditions, target 3% |
| CPU, x264 fallback excluded | Under 2% on average |
| Estimates | Less than 20% off the real size, after 5 minutes of play |
| 4 hour evening | No crash, stable memory |

Measure FPS and latency with PresentMon: three runs with nothing, three with the app and three with the OBS Replay Buffer, in the same situation.

## Work order

1. Capture the screen for 10 seconds to a file, in SDR, without a buffer.
2. Add the two audio tracks.
3. Move to the buffer and the configurable shortcut.
4. Add automatic codec selection, high frame rates and the estimates.
5. Add HDR.
6. Add robustness and the tray icon.
7. Write `RESULTS.md` with in-game FPS, latency, buffer RAM and clip size for:
   - the screen capture and the game capture
   - AV1, HEVC and H.264 (a command-line option, for tests only, forces the codec)
   - 60, 120, 240 and 480 frames per second

Stop after each point so that I can test in game.

## If something blocks

If `libobs-rs` cannot do something this brief asks for, do not work around it silently. Describe the blocker, then propose the fallback: a portable OBS shipped with the app, hidden and driven through obs-websocket.

## Rules

- No memory reading in games. No injection either, except OBS's own signed game capture, in the exclusive fullscreen case described under Video.
- No data sent over the network, except downloading the OBS files.
- Everything in the repository is in English: code, comments, logs, documentation, commits and pull requests.
- Commits without any "Co-authored by" line.
