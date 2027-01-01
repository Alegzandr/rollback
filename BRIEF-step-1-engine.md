# Rollback, step 1: clipping engine

Name: Rollback. The repository is `rollback`, the engine is `Rollback.exe` and the interface is `Rollback-UI.exe`.

## Goal

A Windows executable in Rust, with no interface, that always keeps the last few minutes of the screen in memory. A keyboard shortcut saves them to a file.

It must work on the desktop and in any game, from the first launch, with no scene for the user to set up and without OBS installed. Good defaults come first: Rollback picks them for this PC instead of asking the user. Nothing is asked at first launch, and Rollback must be right for most players without ever opening the settings. Only choices that are useful to a player can be changed. Technical choices, such as the codec and HDR, are made by Rollback and are not offered as settings.

This step is there to validate the capture and how light it is. Nothing else.

## Out of scope

Interface, gallery, trimming, sharing, automatic cleanup, game detection other than noticing exclusive fullscreen.

## Stack

- Rust, Windows 10 (version 2004 or later) and Windows 11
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
| Resolution | 1080p, or the one of the screen if it is lower | Native, or any lower resolution |
| Frames per second | 60, or the refresh rate of the screen if it is lower | Any value up to 120, or to the screen refresh rate if it is lower |
| Clip folder | `Videos\Rollback` | Any folder |
| Sound to record | The output Windows uses | Any plugged output |
| Microphone | The one Windows uses | Any plugged microphone |

For the frame rate, the codec and HDR, log what was chosen and why.

## Behavior

### Video
- Capture the main screen, with no injection, for the desktop and for every game that allows it.
- Exception: since Windows 11 24H2, a game in true exclusive fullscreen hides from every screen capture. For such a game only, and only once the screen capture is confirmed empty, or proven stuck on one picture while the game moves, add OBS's game capture on top of the screen, then remove it when the game leaves. It is automatic, with no setting.
- Never use the game capture in CS2 or in games known to refuse it. The list is a text file in the repository, with a source for each entry. These games stay on the screen capture.
- Test both OBS screen capture methods, DXGI and Windows Graphics Capture, then keep the better one based on measurements. Kept: DXGI. Both recorded 600 frames without a late or skipped one, but behind an exclusive game WGC freezes without a sign, while DXGI gives nothing, which can be detected.
- 1080p and 60 frames per second by default (Alex, 2026-12-29). Keep the shape of the desktop, and never enlarge a smaller one: 2560 x 1440 gives 1920 x 1080, 3440 x 1440 gives 2580 x 1080.
- Up to the native resolution when the user asks for it.
- 120 frames per second at most (Alex, 2027-01-01), within the screen refresh rate and what the encoder can really sustain.

### Games at another resolution
Players often run a game in 4:3 stretched over a 16:9 screen. Their clip must look like what they saw.

- Always record in the shape of the desktop, from the resolution the user chose in Windows, not the temporary one a game switches to.
- When the picture of the game has another size, stretch it to the desktop. Automatic, with no setting. This holds for the screen capture and for the game capture.
- The buffer goes on when a game changes the resolution. It only restarts when the desktop's own resolution changes.
- Never stretch on an ultrawide desktop: keep the shape of the game, with black bars.
- A desktop in 4:3, or narrower than 16:9, is recorded as is. The interface offers to stretch the clip afterwards.

### Audio
- Track 1: PC sound, stereo.
- Track 2: microphone, forced to mono and centered.
- Follow the Windows default devices, even when they change along the way, unless the user chose one. A chosen device that is unplugged gives way to the default one until it is back. The buffer goes on.
- Rollback's own sounds are never in a clip. The sound of the game has no gap while they play.
- With no microphone plugged in, carry on with track 1.

### Buffer
- In RAM only. Nothing is written to disk before the shortcut is pressed.
- Safety limit: a quarter of the PC's RAM. When it is reached, the oldest frames go first.
- Continuously measure the real bitrate and expose these estimates to the interface:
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
- MP4 file in the clip folder, named `YYYY-MM-DD_HH-MM-SS_application.mp4`, with the name of the foreground application.
- If the chosen folder is missing or cannot be written, such as on an unplugged drive, save in the default folder rather than lose the clip, and log it.
- Hybrid MP4, so that a crash or power cut during the write leaves a readable file. OBS's own hybrid MP4 output cannot save the replay buffer, which goes through FFmpeg, so use FFmpeg's `movflags=hybrid_fragmented` through the buffer's `muxer_settings`. If it does not survive a cut in the middle of a real save, record in MKV and export in MP4.

### Robustness
- Recover on its own after sleep, a resolution change, an unplugged screen or a graphics driver restart.
- Pause the capture while the Windows session is locked.
- Tray icon handled by the Rust engine. A double click opens the interface. A right click shows Open and Quit, plus Update only while an update is ready to apply. Quit stops everything, the engine included. Labels in English and French, following the Windows language: French if Windows is in French, English otherwise.
- Logs in a file, in English.

### Installation and updates
- One silent installer, for the current user, with no question and no administrator rights. OBS comes in the package, reduced to the parts Rollback uses. Rollback then starts with Windows, which the user can turn off in the settings of Windows.
- The engine and the interface are installed and updated together, as one version.
- Updates come from the GitHub releases and install themselves. The engine looks at launch, then every 6 hours, because it runs for days.
- An update restarts the engine and empties the buffer. Never download nor apply one while something covers the screen, during a save, or while the interface is open. Apply it at launch, in the first 2 minutes, or once the PC has been left alone for longer than the buffer lasts, 10 minutes at least.
- "Update" in the tray menu applies it without waiting for the PC to be left alone.
- Clips, settings and logs stay outside the installation folder. Neither an update nor an uninstall touches them.
- Releases are not signed, for lack of a budget: Windows warns about an installer downloaded with a browser.

## Contract with the future interface

- The engine never depends on the interface. It starts, records and saves without it.
- The Electron interface will be a separate process, launched from the tray icon. Minimizing or closing the window sends it to the tray: every Electron process quits, and only the engine goes on.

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
| 4:3 game on a 16:9 desktop | Clip in 16:9, in the shape of the desktop |
| Ultrawide desktop | Never stretched, black bars instead |
| HDR | Faithful colors on an HDR screen, SDR version neither gray nor blown out |
| FPS loss in game, at 60 frames per second | No more than the OBS Replay Buffer in the same conditions, target 3% |
| CPU, x264 fallback excluded | Under 2% on average |
| Estimates | Less than 20% off the real size, after 5 minutes of play |
| Update available during a game | Nothing happens before the game ends |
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
   - 60 and 120 frames per second

Since 2026-12-28, go through all of them without stopping. What only a real game can tell is tested at the end.

## If something blocks

If `libobs-rs` cannot do something this brief asks for, do not work around it silently. Describe the blocker, then propose the fallback: a portable OBS shipped with the app, hidden and driven through obs-websocket.

## Rules

- No memory reading in games. No injection either, except OBS's own signed game capture, in the exclusive fullscreen case described under Video.
- No data sent over the network. The only connections are to GitHub: to look for updates and download them and, for a copy that was not installed, to download the OBS files.
- Everything in the repository is in English: code, comments, logs, documentation, commits and pull requests.
- Commits without any "Co-authored by" line.
