# Rollback, step 2: interface

To start once step 1 is validated in game.

Name: Rollback. The repository is `rollback`, the engine is `Rollback.exe` and the interface is `Rollback-UI.exe`.

## Goal

A gallery and a re-cut screen, in a window that opens fast, runs smoothly, and disappears completely when it is not visible.

## Chosen screens

The first mockups (https://claude.ai/artifact/Wdp58Px294zoHSwpr6mCgg) only settled how the screens work. The look is the one of the app since 2026-12-29: the pictures of the clips come first, controls stay around them. Style rules: `brand/DESIGN.md`, which is authoritative for colors, sizes and components.

- **Reel**: the most recent day opens the gallery in large. Its last clip is whole, on the right, with its name, a star and "Adjust". The clips before it are slices cut like the chevrons of the logo, which open under the mouse. The ones that do not fit get the first row of the timeline. Enter opens the last clip.
- **Gallery, Timeline view (default)**: under the reel, one row per day, each clip placed at its time. A day runs from 6 AM to 6 AM, so that an evening is not split. The scale adapts to the times of the clips shown, and busy hours get more room. Clips never overlap: they move apart, then get narrower.
- **Gallery, List view**: to find older clips. List by day with length and size, large preview on the right.
- **Finding a clip**: the timeline must be at least as practical as the list, or nobody will use it. The mouse goes through a clip from left to right, on the same scale as the re-cut screen, with the time before F8. A click opens the clip at that moment. The arrow keys go from clip to clip in every direction. Both views share a choice of month and a choice of game, which only show when there are several. Rollback opens with every game, so that the clip that was just saved is never hidden.
- The last view chosen is remembered. "Favorites" is an entry in the menu and filters both views.
- **Adjusting a clip**: the length of the buffer is never the right length of a clip. Keeping the right moment is what comes naturally after a save, not an export. A single timeline, the shortcut on the right, more and more precise as it gets closer to it. The last 30 seconds are ready, and 15 s, 1 min and everything are one click away.
- **"Keep this moment"** (primary action, or Enter): cuts the recording without a new encoding, so the quality and the weight per second are those of the game, and it takes about a second. The moment becomes the clip, for good: it takes the place of the recording, which goes to the recycle bin. If Windows refuses, nothing changes. A power cut never loses both.
- **What is shown is what is cut**: a copy can only begin at a key frame, one per second. The start only stops there, the timeline marks these points, and the first picture shown is the first one of the file, in every player. The end stops where it is put, with at most a few pictures more.
- **Buttons**: no Share button. "Favorite", a star, protects the clip from cleanup, on or off. The same star is next to every clip of the gallery. In the re-cut screen, F does it too. "Open folder" shows the current clip in Windows Explorer, and is also in the gallery, in both views.
- **After the moment, two ways out**: "Export for socials" for a file ready to post, and "Edit in SelfCut" for a real editing job. Nobody should have to go through an editor just to send a clip to friends. Both only show once the clip was adjusted: right after "Keep this moment", then on that clip in the list and at the top of the re-cut screen. There, they wait while the selection differs from what is kept, since the file is what is sent. A clip that was adjusted can always be adjusted again. See "Export for socials" and "SelfCut".
- **Clips narrower than 16:9** (4:3, 5:4, 16:10 desktops): the app always shows them stretched to 16:9, in playback, thumbnails and hover preview. Clips in 16:9 or wider are never stretched. The engine already records at the desktop resolution, so a game in 4:3 on a 16:9 desktop needs nothing here.
- **Going back**: on these clips only, the re-cut screen has a "Stretch to 16:9" button, on by default. Turning it off shows the original format, which matters on native 16:10 screens such as many laptops. The choice is remembered for clips of the same size, so it is made only once. Nothing in the settings. Ignore differences under 2%, because sizes such as 1360 x 768 are 16:9 in practice.
- **First launch**: the gallery opens straight away, with no welcome screen, no tutorial and no question. While it is empty, it says so, and which key saves a clip.
- **Settings**: good defaults come first, so that most players never open this screen. Only choices that are useful to a player: shortcut, clip length, clips folder, frame rate, resolution, maximum space, sound to record, microphone and start with Windows. Before adding one, look for a default that makes it unnecessary. Each row shows what Rollback chose, why, and lets the user change it. No codec or HDR setting: they are too technical, the engine decides.
- **Menu**: Clips, Favorites, Settings and the space used, in the title bar, to leave the full width to the clips. The re-cut screen replaces it with the name of the clip.
- **States**: empty, loading, error and success are covered on every screen.
- **Style**: neutral grays and a single accent, the logo yellow `#FFDD14`, reserved for the primary action, the active item and the selection. Mona Sans font, bundled. One dark theme, whatever Windows uses (Alex, 2027-01-01).
- **Logo**: SVG files in `brand/logo/`. The ROLLBACK name is a drawing, never typed in a font. The app shows the full version, with its speed cuts. The version without them is only for icons below 48 px, such as the tray.

## Languages

- The interface exists in English and French. It follows the Windows language, with no setting: French if Windows is in French, English otherwise.
- No text written directly in components. All of it lives in two files, one per language, with the same keys. A missing key fails the build.
- Dates, times, numbers and sizes follow the format of the displayed language.
- Layouts must hold with the longer of the two texts.
- No translation library: two files and one function are enough.

| English | French |
|---|---|
| Clips | Clips |
| Favorites | Favoris |
| Settings | Réglages |
| Timeline | Frise |
| List | Liste |
| Favorite | Favori |
| Open folder | Ouvrir le dossier |
| Clips folder | Dossier des clips |
| Move clips | Déplacer les clips |
| Leave clips | Laisser les clips |
| Missing | Introuvable |
| Adjust | Ajuster |
| Keep this moment | Garder ce moment |
| Start here | Début ici |
| End here | Fin ici |
| Stretch to 16:9 | Étirer en 16/9 |
| Export for socials | Exporter pour les réseaux |
| Edit in SelfCut | Monter dans SelfCut |

## Export for socials

One click opens the list of sites, a second one starts. No setting: Rollback knows what each site accepts.

| Site | File |
|---|---|
| Discord | Under 20 MB, the limit of a free account since August 2026. The picture gets smaller when the clip is long, 10 minutes at most |
| YouTube | The picture of the clip as it is, or the size of the clip, up to 60 frames per second, at the bitrate YouTube recommends |
| TikTok, Reels, Shorts | 1080 x 1920, the middle of the picture, 3 minutes at most |
| X | 720p, 2 min 20 s at most |

- H.264 in SDR, which plays everywhere, whatever the clip was recorded in.
- The picture is not encoded again when the site takes it as it is: nothing is lost, and it takes about a second. YouTube encodes everything itself and reads AV1, HEVC and H.264, so this is the usual case there. Discord only gets it when the clip is in H.264 and already under the limit. HDR, a picture to stretch or more than 60 frames per second need a new encoding.
- Quality for a given size comes before speed: each graphics card gets the best settings that it accepts, and the processor only works when no card can.
- The sound of the game and the microphone are mixed in one track. Discord, browsers and phones only play the first track of a file: without this, nobody hears the voice.
- The clip itself never changes. The file goes in `Exports`, inside the folder of the clips. It belongs to the user: it is not in the gallery, does not count in the limit, and the cleanup never touches it.
- One export at a time, by the graphics card when it can, at low priority. It goes on when the window closes, and can be cancelled.
- Choosing another part of the picture, a title or music belongs to SelfCut.

## SelfCut

[SelfCut](https://selfcut.alegzandr.com) is a video editor that runs in the browser, where nothing is uploaded. It is for everything that is more than a file to post.

- The file of the clip is sent as it is. It does not change.
- Rollback opens `https://selfcut.alegzandr.com/app/#receive=PORT.TICKET` in the browser of the user. The page then asks `GET http://127.0.0.1:PORT/v1/clip` with `Authorization: Bearer TICKET`, and gets the bytes and the name of the file.
- This is the only network port that Rollback ever opens. It listens on this PC only, on 47821, 47822 or 47823, for a single complete transfer or five minutes. It answers no other origin than SelfCut, and nobody without the ticket.
- If the window closes before the browser took the file, its process stays hidden until the transfer is over.
- AV1 stays first for recording, by choice. Premiere does not open AV1: these users have to convert the file themselves.

## Rule number one

**Window closed or minimized: no Electron process.**

- Closing or minimizing the window quits the application at once. Only the tray icon of the engine remains: a double click opens the interface, a right click offers Open and Close, plus Update only while an update is ready to apply.
- When it is reopened, the user gets back the same view, the same clip, the same selection and the same position.
- A moment being kept, or an export, is finished anyway, because the engine does it.
- A game that comes to the front closes the window too, even on another screen, to get its memory (Alex, 2027-01-01). If the user was adjusting a clip, or waiting for an export or a move, the window comes back where it was once the game has ended, and says how the export went. Otherwise it stays closed, as it does when it was closed before the game. Windows does not tell games from other programs: a browser, a video player, a screenshot, the lock screen or a maximized window does not count.
- Window visible but inactive, for example opened again on a second screen during a game: playback paused, no animation, no rendering.
- No launch of the interface at Windows startup. Only the engine starts, with its tray icon. "Start with Windows" in the settings is on after the first installation. It is the switch of the Windows task manager, so both always agree, and an update never turns it on again.

## Budgets

To be measured on the installed version, not in development. A budget that is exceeded blocks the release.

| Measure | Budget |
|---|---|
| Electron processes, window closed | 0 |
| Launch to visible gallery | Under 1 s |
| Opening the last clip, ready to trim | Under 1.5 s |
| Keeping a moment | Under 2 s |
| Total RAM, gallery open | Under 250 MB |
| Total RAM, re-cut in progress | Under 450 MB |
| CPU, window open and idle | Under 0.5% |
| Dragging a handle | Smooth at the screen refresh rate |
| Frame shown after seeking in the video | Under 100 ms |
| JavaScript loaded at startup | Under 200 KB compressed |

RAM: add up all the Electron processes.

## Who does what

**The Rust engine does all the heavy work**: thumbnails, waveform, database reads, trimming, exports, HDR to SDR conversion, cleanup.

**The interface displays and sends orders.** It never runs FFmpeg and never reads the database directly.

## Technical rules

### Processes
- One window, one renderer process.
- Context isolation and sandbox enabled, no Node in the page.
- Communication with the engine through a local named pipe. No open network port, except for SelfCut.

### Startup
- A single bundle for the gallery, with the re-cut screen loaded right after.
- V8 code cache enabled.
- Window shown only when the gallery is ready, its letters and pictures included, 250 ms later at most. It opens where it was, maximized if it was.
- No network request at startup. Fonts bundled.

### Gallery
- Thumbnails as still images, created by the engine at save time.
- Only visible thumbnails are loaded, in Timeline as in List.
- Only the days close to the visible area are in the page.
- Going through a clip shows the strip of pictures made for the re-cut screen, without decoding the video. The video plays once the mouse rests: one player at a time, released as soon as the mouse leaves.

### Re-cut
- Timeline drawn in a canvas, redrawn only when something changes.
- Moving the handles and the playhead does not go through React state.
- Video decoding by the graphics card, to be checked for AV1, HEVC and H.264.
- The two audio tracks must be heard and adjusted separately. A regular video tag only plays one, so validate the solution in a prototype before building the screen.
- Stretched clips: the recorded file never changes. A moment that is kept stays lossless, and only writes the display format in the MP4.
- A moment is copied from a key frame, the only place where a copy can begin. Measured: 0.2 s for 30 s out of a clip of 1.1 GB, 1.2 s for the 5 minutes.
- Video and memory released when leaving the screen.

### Dependencies
- React, and nothing else without a written justification: no component library, no animation library, no heavy state manager.
- Installer: remove the unused Chromium languages, keeping English and French, and the spell checker.

### Animations
- Short, and on position and opacity. The rules are in `brand/DESIGN.md`, under Movement.
- The picture of a clip travels between the gallery and the re-cut screen with the view transitions of Chromium: no library.
- No looping animation, no full-screen blur.

## Clips folder

- Default: `Rollback` in the Windows Videos folder. The user can pick another one with the Windows folder picker, and the setting shows the free space on that disk.
- If the user picks the root of a disk, create a `Rollback` folder in it. If Rollback cannot write there, say so and keep the previous folder.
- The change applies to the next clip. If the previous folder holds clips, ask what to do with them, with their number and size: "Move clips" or "Leave clips". Cancel keeps the previous folder. With no clip there, or if that folder cannot be reached, ask nothing.
- Clips left behind stay where they are, and stay in the gallery with the others.
- Rollback only counts, shows and cleans the files it created. Other videos in the same folder are never touched.

### Moving clips

- The engine does the work, so it goes on with the window closed. The settings show the progress and a "Stop" button.
- Before starting, check that the new disk can hold every clip and still keep the 5 GB reserve. Otherwise only offer to leave them, and say how much space is missing.
- Move one clip at a time. Clips stay in the gallery, playable, during the whole move.
- On the same disk, rename the files. On another disk: copy under a temporary name, compare the copy with the original, update the library, and only then delete the original. This is the only case where Rollback deletes a file without the recycle bin, because a checked copy exists.
- Never overwrite a file: if the name is taken, add a number.
- After a stop, a crash, a power cut or an unplugged disk, every clip exists in full in at least one of the two folders. At the next start, remove incomplete copies and resume. "Stop" is final: moved clips stay in the new folder, the others stay in the old one.
- Paused while a full-screen application is in front, so that a game never shares the disk with a move. A clip that is being played, cut, exported or cleaned waits for its turn.
- A clip counts only once in the limit during the move. If a file cannot be moved, leave it in place, go on with the others, and say so at the end.

### Clips on several disks

- One single limit for all of them, as in the settings. Cleanup follows the same order everywhere, and each clip goes to the recycle bin of its own disk.
- Free space (the 5 GB reserve and the 20 GB warning) is checked on the disk of the current folder, because this is where the next clip goes.
- If the user never changed the limit, compute the default again for the new disk, but never below the space already used. A limit chosen by the user does not change.

### When the folder cannot be reached

For example an unplugged external disk.

- Never lose a clip: save it in the default folder, with the usual confirmation sound. If that fails too, play the failure sound.
- The gallery shows a banner with the missing folder, where clips go in the meantime, and a button to change the folder. Nothing on screen during a game.
- Clips from the missing disk stay in the gallery, dimmed and marked "Missing". They cannot be played or adjusted, do not count in the limit, and are never cleaned or removed from the library.
- As soon as the folder is back, use it again without asking. Clips saved in the meantime stay where they are.

## Automatic cleanup

- A single rule: a maximum space, in GB or TB. No rule in days.
- Default: 10% of the disk that holds the clips, between 25 GB and 200 GB. A 1 TB disk gives 100 GB, about 90 clips of 5 minutes. The floor keeps around twenty clips on a small disk, and the ceiling avoids filling a large one with clips nobody will watch again.
- The user can change this limit, up to the size of the disk, with an estimate of the number of clips.
- If the disk is already nearly full at first launch, lower this default so that 20 GB stay free.
- The limit counts every clip in the library, whatever the folder or disk.
- No cleanup during a game.

### What leaves first

1. Clips without a kept moment, from oldest to newest.
2. Adjusted clips, from oldest to newest.
3. Favorites never leave.

- The most recent clips that are not favorites are left alone, up to 10% of the limit. Otherwise, once favorites and edited clips fill the limit, each new clip would leave as soon as it is saved.
- Everything goes to the Windows recycle bin, where it can still be recovered. If Windows cannot put a file there, keep the file and show a warning. Never delete it permanently.

### When favorites fill the limit

1. **Paused**: favorites take more than 90% of the limit. Cleanup stops, and nothing is deleted. New clips are still saved, above the limit.
2. **Warning**: a banner in the gallery says how much space favorites take and opens them, and the space used turns orange in the menu. Nothing on screen and no extra sound during a game.
3. **Back to normal**: as soon as favorites are at 90% or less, because some were removed or the limit was raised, cleanup resumes by itself.
4. **Catching up**: whenever the total is above the limit, each new save sends at most twice its own size to the recycle bin, and always at least one clip. The excess shrinks little by little, and clips saved during the pause do not disappear all at once.

- While catching up, the gallery says how many clips are above the limit, with a "Clean now" button. It shows the number of clips and their size before doing it. Lowering the limit in the settings follows the same path.

### When the disk is full

- Always keep 5 GB free. Before each save, check that the free space reported by Windows, minus the size of the clip, stays above this reserve. The same check applies to moments.
- Below it, the clip is not saved: failure sound, and a banner in the gallery with the reason. The buffer keeps running, and saving works again by itself as soon as there is room.
- A clip in the recycle bin still takes up disk space until the bin is emptied. Never count it as freed space, and never send more clips there because the disk itself is low: it would free nothing.
- If less than 20 GB are free, show a warning in the gallery that suggests emptying the recycle bin, before saving stops.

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
