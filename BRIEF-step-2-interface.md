# Rollback, step 2: interface

To start once step 1 is validated in game.

Display name: Rollback. Repository, package and executable name: `rollback-clips`, to avoid clashes with similar names.

## Goal

A gallery and a re-cut screen, in a window that opens fast, runs smoothly, and disappears completely when it is not visible.

## Chosen screens

Reference mockups: https://claude.ai/artifact/Wdp58Px294zoHSwpr6mCgg (page "Rollback, charte et écrans", with French labels). Style rules: `brand/DESIGN.md`, which is authoritative for colors, sizes and components.

- **Gallery, Timeline view (default)**: one row per day, each clip placed at its time. A day runs from 6 AM to 6 AM, so that an evening is not split. The scale adapts to the times of the clips shown. When two clips overlap, the most recent one is in front.
- **Gallery, List view**: to find older clips. List by day with length, size and status, shortcuts by month, preview on the right.
- The last view chosen is remembered. "Kept" is an entry in the sidebar and filters both views.
- **Re-cut**: a single timeline, F8 on the right, more and more precise as it gets closer to F8. Suggested selection: the last 30 seconds. "Start here" and "End here" buttons and 0.1 s steps, because the timeline is not very precise far from F8.
- **Outputs of the re-cut screen**: no Share button. Two outputs and a way to reach the files.
  - **Keep** (primary action): the selection in original quality, copied without re-encoding, for a video editor. The two audio tracks stay separate and at their original volume. The file is never cleaned up.
  - **Light version**: the selection in H.264, SDR, under 10 MB, with both audio tracks mixed at the chosen volumes. Resolution and frame rate go down automatically to fit. The file is copied to the clipboard, ready to paste into a chat.
  - **Open folder**: opens Windows Explorer with the current file selected. Also in the gallery, in both views.
- **4:3 clips**: the engine already stretches them to 16:9 when the player saw them that way. In case it got it wrong, the re-cut screen shows a single "Stretch to 16:9" button, on or off, only on 4:3 clips recorded on a 16:9 screen. It applies to playback and to both outputs. A correction is remembered for the same captured resolution on the same screen, so no game has to be identified. Nothing in the settings, and never on an ultrawide screen.
- **First launch**: the gallery opens straight away, with no welcome screen, no tutorial and no question. While it is empty, it says which key saves a clip.
- **Settings**: good defaults come first, so that most players never open this screen. Only choices that are useful to a player: shortcut, clip length, frame rate, resolution and maximum space. Before adding one, look for a default that makes it unnecessary. Each row shows what Rollback chose, why, and lets the user change it. No codec or HDR setting: they are too technical, the engine decides.
- **Sidebar**: Clips, Kept, Settings, and the space used at the bottom. Hidden in the re-cut screen, to leave the full width to the timeline.
- **States**: empty, loading, error and success are covered on every screen.
- **Style**: neutral grays and a single accent, the logo yellow `#FFDD14`, reserved for the primary action, the active item and the selection. Oxanium font, bundled. Dark or light theme, following Windows, with no setting.
- **Logo**: SVG files in `brand/logo/`. The ROLLBACK name is a drawing, never typed in a font. Below 48 px, use the version without the cuts.

## Languages

- The interface exists in English and French. It follows the Windows language, with no setting: French if Windows is in French, English otherwise.
- No text written directly in components. All of it lives in two files, one per language, with the same keys. A missing key fails the build.
- Dates, times, numbers and sizes follow the format of the displayed language.
- Layouts must hold with the longer of the two texts.
- No translation library: two files and one function are enough.

| English | French |
|---|---|
| Clips | Clips |
| Kept | Gardés |
| Settings | Réglages |
| Timeline | Frise |
| List | Liste |
| Keep | Garder |
| Light version | Version légère |
| Open folder | Ouvrir le dossier |
| Trim | Couper |
| Start here | Début ici |
| End here | Fin ici |
| Stretch to 16:9 | Étirer en 16/9 |

## Rule number one

**Window closed or minimized: no Electron process.**

- Closing the window quits the application.
- Minimizing the window also quits it after 30 seconds. When it is reopened, the user gets back the same view, the same clip, the same selection and the same position.
- A running export carries on, because it runs in the Rust engine.
- Window visible but inactive, for example on a second screen during a game: playback paused, no animation, no rendering.
- No launch at Windows startup. Only the engine starts.

## Budgets

To be measured on the installed version, not in development. A budget that is exceeded blocks the release.

| Measure | Budget |
|---|---|
| Electron processes, window closed | 0 |
| Launch to visible gallery | Under 1 s |
| Opening the last clip, ready to trim | Under 1.5 s |
| Total RAM, gallery open | Under 250 MB |
| Total RAM, re-cut in progress | Under 450 MB |
| CPU, window open and idle | Under 0.5% |
| Dragging a handle | Smooth at the screen refresh rate |
| Frame shown after seeking in the video | Under 100 ms |
| JavaScript loaded at startup | Under 200 KB compressed |

RAM: add up all the Electron processes.

## Who does what

**The Rust engine does all the heavy work**: thumbnails, waveform, database reads, trimming, export, HDR to SDR conversion, cleanup.

**The interface displays and sends orders.** It never runs FFmpeg and never reads the database directly.

## Technical rules

### Processes
- One window, one renderer process.
- Context isolation and sandbox enabled, no Node in the page.
- Communication with the engine through a local named pipe. No open network port.

### Startup
- A single bundle for the gallery, with the re-cut screen loaded right after.
- V8 code cache enabled.
- Window shown only when the gallery is ready, to avoid a blank screen.
- No network request at startup. Fonts bundled.

### Gallery
- Thumbnails as still images, created by the engine at save time.
- Only visible thumbnails are loaded, in Timeline as in List.
- Only the days close to the visible area are in the page.
- Video preview on hover: one player at a time, released as soon as the mouse leaves.

### Re-cut
- Timeline drawn in a canvas, redrawn only when something changes.
- Moving the handles and the playhead does not go through React state.
- Video decoding by the graphics card, to be checked for AV1, HEVC and H.264.
- The two audio tracks must be heard and adjusted separately. A regular video tag only plays one, so validate the solution in a prototype before building the screen.
- Stretched clips: Keep stays lossless and only writes the display format in the MP4. The light version really scales the picture, because some players ignore that format.
- Keep copies from the keyframe before the selection, so the file can start up to one second early.
- Video and memory released when leaving the screen.

### Dependencies
- React, and nothing else without a written justification: no component library, no animation library, no heavy state manager.
- Installer: remove the unused Chromium languages, keeping English and French, and the spell checker.

### Animations
- Short, and only on position and opacity.
- No looping animation, no full-screen blur.

## Automatic cleanup

- A single rule: a maximum space, in GB or TB. No rule in days.
- Default: 10% of the disk that holds the clips, between 25 GB and 200 GB. A 1 TB disk gives 100 GB, about 90 clips of 5 minutes. The floor keeps around twenty clips on a small disk, and the ceiling avoids filling a large one with clips nobody will watch again.
- The user can change this limit, up to the size of the disk, with an estimate of the number of clips.
- If the disk is already nearly full at first launch, lower this default so that 20 GB stay free.
- When the limit is reached, the oldest clips that are not kept go first, to the Windows recycle bin, where they can still be recovered.
- The limit only counts the clips folder. A clip in the recycle bin still takes up disk space until the bin is emptied, so never send more clips there because the disk itself is low on space: it would free nothing.
- If less than 20 GB are free on the disk, show a warning in the interface that suggests emptying the recycle bin.
- A kept clip is never deleted. If kept clips fill the space on their own, show a warning in the interface.
- No cleanup during a game.

## Transparency

One line in the settings, with the real values:

> Engine: 60 MB, buffer: 1.1 GB for 5 min, interface: closed while you play

## Work order

1. Empty window with opening, closing and state restore. Measure the starting budgets.
2. Prototype of video playback with two audio tracks, in AV1, HEVC and H.264.
3. Gallery: Timeline view, then List view.
4. Re-cut.
5. Settings and automatic cleanup.
6. Script that measures every budget and writes `BUDGETS.md`.

Stop after each point so that I can test.

## If a budget does not pass

Do not raise it silently. Give the measurement, the cause and the options.

## Rules

- Everything in the repository is in English: code, comments, logs, documentation, commits and pull requests. French only appears in the French language file and in quoted labels.
- Commits without any "Co-authored by" line.
