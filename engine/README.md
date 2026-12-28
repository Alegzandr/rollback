# Rollback engine

Windows executable that records the screen through OBS's library. It is being built in the order set by the engine brief at the root of the repository.

**Current step: 2 of 7.** It records the primary screen to MP4 for 10 seconds. Track 1 holds the PC sound in stereo, track 2 the default microphone in mono. There is no buffer or shortcut yet.

A black or frozen picture is reported in `engine.log`, along with the level of each track.

### Exclusive fullscreen

Since Windows 11 24H2, a game in true exclusive fullscreen ("Hardware: Legacy Flip" in PresentMon) hides from every screen capture. When such a game leaves the DXGI capture empty for 5 seconds, Rollback adds OBS's game capture on top of the screen, for that game only, and removes it when the game leaves. Every other game is filmed through the screen, and nothing is loaded in it.

- Game capture loads OBS's signed hook in the game. Programs listed in `no-game-capture.txt` are never entered: add a line there to exclude one.
- Vulkan games in exclusive fullscreen are not covered: OBS's Vulkan hook has to be registered in Windows, where every Vulkan game would load it.

## Run

1. Put `Rollback.exe` in its own folder: on first launch it downloads OBS 32.1.0 next to itself.
2. Start it, then switch to your game within 5 seconds.
3. A sound marks the start and the end of the recording.

Clips go to `Videos\Rollback`, logs to `%LOCALAPPDATA%\Rollback\logs` (`engine.log` and `obs.log`). Run with `--help` for the options.

## Build

Requires Rust and the Visual Studio C++ build tools on Windows.

```
cd engine
cargo build --release
```

Any other system can still run `cargo clippy`, without linking.

## Layout

| File | Role |
|---|---|
| `src/capture.rs` | The only module that touches libobs |
| `src/exclusive.rs` | Notices a game in exclusive fullscreen |
| `src/picture.rs` | Notices a black or frozen picture |
| `src/system.rs` | Windows calls: screen, fullscreen program, folders, sounds |
| `src/args.rs` | Temporary command line options, until `config.toml` |

## Licence

GPL-3.0-or-later, as required by OBS and libobs-rs.
