# Services

What the interface asks of the engine, apart from recording: the library of clips, their previews, the moments that are kept, the exports, the cleanup, moving the clips to another folder and the settings. A library that `Rollback.exe` embeds, so that nothing runs once the window is closed except the engine.

| File | Role |
|---|---|
| `lib.rs` | What the engine sees: `Services`, and the `Host` trait for what only the engine knows |
| `server.rs` | The named pipe the interface talks to |
| `pipe.rs` | Who may open that pipe |
| `core.rs` | The state shared by everything, and the snapshot sent to the interface |
| `library.rs`, `db.rs`, `probe.rs` | The clips on the disk, the SQLite database, and reading MP4 files |
| `preview.rs` | Thumbnail, strip of pictures, waveforms and the microphone track |
| `moments.rs`, `ffmpeg.rs` | Cutting a clip without a new encoding, and running FFmpeg |
| `exports.rs` | Files ready for Discord, YouTube, TikTok and X |
| `cleanup.rs`, `moving.rs` | Which clips leave, and moving a folder safely |
| `settings.rs` | Edits `config.toml` and keeps its comments |

FFmpeg is a separate program at idle priority, one at a time. `packaging/ffmpeg.sh` fetches the exact build that is shipped.

## The pipe

`\\.\pipe\rollback-` followed by the name of the user in lowercase, as hexadecimal UTF-8. Only the programs of this user can open it, and not the sandboxed ones: see `pipe.rs`. One JSON message per line:

```text
{"id": 1, "method": "clip.favorite", "params": {"id": 12, "favorite": true}}
{"id": 1, "result": null}
{"id": 2, "error": {"code": "...", "message": "..."}}
{"event": "changed", "data": null}
```

`leave` asks the window to close, and `quit` says that Rollback itself ends. After `changed`, the interface asks for the whole `snapshot` again. The methods are in `server.rs`, and their types on the other side in `ui/src/shared/types.ts`.

## Work on it

```text
cargo test                                                     # needs ffmpeg in the PATH
cargo run --example standalone -- DATA_FOLDER CLIPS_FOLDER PIPE # the services without recording
```

On Linux, checking the Windows code needs no Windows toolchain, only a stand-in for the C compiler of SQLite. `ar` has to create the file it is asked for:

```text
#!/bin/sh
# /tmp/ar
for a in "$@"; do case "$a" in -out:*|/OUT:*|/out:*) : > "${a#*:}";; *.lib|*.a) : > "$a";; esac; done
```

```text
CC_x86_64_pc_windows_msvc=true AR_x86_64_pc_windows_msvc=/tmp/ar cargo clippy --target x86_64-pc-windows-msvc
```
