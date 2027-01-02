# Engine

`Rollback.exe`: records the screen through OBS's library, keeps the last minutes in memory and writes them when F8 is pressed. It also embeds the [`services`](../services/README.md) of the interface. What it does in each situation, and why, is in [docs/recording.md](../docs/recording.md).

## Run

1. Put `Rollback.exe` in its own folder: on first launch it downloads OBS 32.1.0 next to itself.
2. Start it: the buffer runs at once.
3. Press F8. One sound means that the clip is on the disk, another one that it failed.
4. To quit, right-click the icon next to the clock.

Clips go to `Videos\Rollback`, or to the folder of the settings. If that one cannot be used, the default folder takes over. The rest is in `%LOCALAPPDATA%\Rollback`: `config.toml` for the settings, applied as soon as the file is saved, and `logs`, with `engine.log` and `obs.log`.

## Measure

`.github/perf.py` measures the engine alone: processor, memory and lost frames. CI runs it, and [docs/performance.md](../docs/performance.md) holds the figures.

`examples/bench_game.rs` is a game for measures: always the same scene, which times itself and draws the time in the picture. It needs neither PresentMon nor administrator rights.

`measure.ps1` compares a game's frames per second and latency with and without Rollback, three runs each, through [PresentMon](https://github.com/GameTechDev/PresentMon/releases). It also gives Rollback's own CPU and memory. The results go to the same page.

## Build

Requires Rust and the Visual Studio C++ build tools on Windows.

```
cd engine
cargo build --release
```

Any other system can still run clippy, with `./check.sh --all-targets -- -D warnings`.

The installer and the updates are in [`packaging`](../packaging/README.md).

## Layout

| File | Role |
|---|---|
| `src/capture.rs` | The only module that touches libobs |
| `src/engine.rs` | The main loop: settings, shortcut, screen and buffer |
| `src/spool.rs` | The buffer on the disk, for those who ask for it |
| `src/muxer.rs` | Writes a clip from that buffer, with the program of OBS |
| `src/save.rs` | Writes a clip, away from the main loop |
| `src/config.rs` | `config.toml` |
| `src/tray.rs` | The icon next to the clock, sleep and locked sessions |
| `src/sound.rs` | Plays the two sounds, which `sounds/make.py` makes |
| `src/shortcut.rs` | The global shortcut |
| `src/encoders.rs` | The encoders, and the order in which they are tried |
| `src/rate.rs` | The automatic frame rate |
| `src/estimate.rs` | What clips weigh |
| `src/status.rs` | What the interface shows of the engine |
| `src/library.rs` | Embeds the services, and gives them what only the engine knows |
| `src/window.rs` | Closes the interface when a game comes to the front, and opens it again |
| `src/gauge.rs` | Length and size of the buffer, which OBS does not tell, and whether anything moves |
| `src/exclusive.rs` | Notices a game that leaves the screen capture empty |
| `src/frozen.rs` | Tells a capture stuck on one picture from a game that stands still |
| `src/mp4.rs` | Tells a finished file from a cut one |
| `src/exclusions.rs` | Games that the game capture never enters, built in and from the website |
| `src/picture.rs` | Looks at the points of some pictures, for the check above and for the tests |
| `src/audio.rs` | Lists the sound devices, and captures the PC without Rollback |
| `src/system.rs` | Windows calls: screen, program in front, folders, disk |
| `src/update.rs` | Finds, downloads and applies updates, at the right time |
| `src/args.rs` | Command line options |
