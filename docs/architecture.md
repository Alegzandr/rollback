# Architecture

| Process | Life | Role |
|---|---|---|
| `Rollback.exe` | Always, from the start of Windows | Records, and does all the heavy work: previews, cuts, exports, cleanup, settings, updates. An icon next to the clock, no window |
| `Rollback-UI.exe` | While its window is visible | Displays and sends orders, through a named pipe. Never runs FFmpeg, never opens the database |
| `ffmpeg.exe` | The time of a cut, a preview or an export | At idle priority, one at a time |

The engine never depends on the interface. The pipe and its messages are described in [`services`](../services/README.md), the recording in [recording.md](recording.md).

## Rules that hold everywhere

- **Good defaults before settings.** Rollback picks what suits the PC and says why. Nothing is asked at first launch. Only choices that are useful to a player are offered: the codec and HDR are not.
- **Nothing over a game.** No overlay, no popup, no notification: a sound says that the clip is saved, another one that it is not.
- **Nothing in a game**, except OBS's own signed capture, in exclusive fullscreen and outside the list of excluded games. The memory of a game is never read.
- **Window closed: no Electron process.** Closing or minimizing ends it all. The engine keeps the state of the screen, so the next launch opens where the last one stopped. A clip saved in the meantime comes first: the gallery opens on it.
- **Quitting ends everything.** The menu of the icon, the end of the session, an update, the uninstallation or the task manager: the window goes with the engine, and FFmpeg too. An export is cancelled without leaving a file, a move goes on at the next start. Only a crash leaves the window open, to offer a new start.
- **A game that comes to the front closes the window too**, to get its memory. It comes back once the game has ended only if the user was adjusting a clip, or waiting for an export or a move.
- **Never lose a clip.** If the chosen folder cannot be reached, the clip goes to the default one. Files that Rollback did not create are never touched.
- **English and French**, like Windows, without a setting. No text is written in a component.

## Network

Nothing about the user is sent. Rollback connects to:

- GitHub, for updates and, when the engine was not installed, for the files of OBS,
- https://rollback.alegzandr.com, for the list of games that the game capture never enters.

The only port it opens is the one that hands a clip to [SelfCut](https://selfcut.alegzandr.com): on this PC only, on 47821, 47822 or 47823, for one complete transfer or five minutes, with a ticket that only the opened page holds. The exact exchange is in `ui/src/main/selfcut.ts`.

## Adjusting a clip

- "Keep this moment" copies the recording without encoding it again. The moment takes the place of the recording, which goes to the recycle bin. If Windows refuses, nothing changes, and a power cut never loses both.
- A copy can only begin at a key frame, one per second. The start only stops there, so what is shown is what is cut.
- A clip narrower than 16:9 is played stretched to 16:9, and a button brings its shape back. The picture in the file never changes, only the format it asks to be shown in. Differences under 2% are ignored.

## Exports

| Site | File |
|---|---|
| Discord | Under 20 MB, 10 minutes at most. The picture gets smaller when the clip is long |
| YouTube | The picture of the clip as it is, or its size, up to 60 frames per second |
| TikTok, Reels, Shorts | 1080 x 1920, the middle of the picture, 3 minutes at most |
| X | 720p, 2 min 20 s at most |

The two tracks are mixed in one, as sites and phones only play the first. The picture is only encoded when the site needs it, in H.264 and SDR, and quality for a given size comes before speed. Files go to `Exports`, next to the clips. They belong to the user: they are not in the gallery, and the cleanup leaves them alone.

An export that was already made is given again at once, if the clip, the site and the encoding settings are the same, and if the user left the file as it was in `Exports`. Otherwise it is made again, and never over a file that is there.

## Cleanup

- One limit for every folder, in GB or TB. By default 10% of the disk, between 25 and 200 GB, less when 20 GB would not stay free.
- Clips leave for the recycle bin, never for good: first those without a kept moment, then the adjusted ones, each from the oldest. Favorites never leave, nor do the most recent clips, up to 10% of the limit. Never during a game.
- When favorites take more than 90% of the limit, the cleanup pauses and the gallery says so. Clips are still saved.
- Above the limit, each save sends at most twice its own size to the recycle bin, and at least one clip, so that the clips of a pause do not vanish all at once.
- 5 GB always stay free on the disk: below, a clip is not saved. A clip in the recycle bin still takes its space.

## Deleting a clip

- Deleted clips leave the screen at once, without a question. Only a favorite asks first.
- The library marks them, and their files stay where they are as long as the interface offers to undo. They go to the recycle bin when the offer ends or the window closes, after the game if there is one, even if the engine stopped in between.
- If Windows refuses, the clip comes back and the gallery says so.

## Clips deleted from Windows

- What is deleted or renamed in the Explorer leaves the gallery: when the window comes to the front, and every 10 seconds while it stays open outside a game. A whole folder counts too. A file put back in the folder of the clips comes back with its star, and its state if it holds a kept moment.
- A disk that is unplugged, or another one that took its letter, proves nothing: its clips stay, marked as missing, with their stars. The library remembers the serial number of the disk of each folder to tell.
- A missing clip can still be deleted by hand. Its file goes to the recycle bin once its disk is back.

## Moving the clips to another folder

- One clip at a time, each playable during the whole move. Paused while something covers the screen.
- On the same disk, a rename. On another one: a copy under a temporary name, compared with the original, then the library is updated, and only then is the original deleted. At any time, each clip exists in full in one of the two folders.
- A name already taken gets a number. Nothing is overwritten.
