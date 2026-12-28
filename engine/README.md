# Rollback engine

Windows executable that records the screen through OBS's library. It is being built in the order set by the engine brief at the root of the repository.

**Current step: 1 of 7.** It records the primary screen to MP4 for 10 seconds with each capture method: the screen through DXGI, the screen through Windows Graphics Capture (WGC), then only the foreground window through WGC and through BitBlt. A black or frozen picture is reported in `engine.log`. There is no sound, buffer or shortcut yet.

## Run

1. Put `Rollback.exe` in its own folder: on first launch it downloads OBS 32.1.0 next to itself.
2. Start it, then switch to your game within 5 seconds.
3. A sound marks the start and the end of each recording.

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
| `src/picture.rs` | Notices a black or frozen picture |
| `src/system.rs` | Windows calls: screen, foreground window, folders, sounds |
| `src/args.rs` | Temporary command line options, until `config.toml` |

## Licence

GPL-3.0-or-later, as required by OBS and libobs-rs.
