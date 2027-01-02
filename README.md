<p align="center"><img src="brand/logo/app-icon.svg" width="112" alt=""></p>
<h1 align="center">Rollback</h1>
<p align="center">The last minutes of your game are always in memory. Press F8 and they become a clip.</p>
<p align="center"><a href="https://rollback.alegzandr.com/">Website</a>&emsp;<a href="https://rollback.alegzandr.com/docs/">Documentation</a>&emsp;<a href="https://github.com/Alegzandr/rollback/releases/latest">Download</a></p>

![The gallery of Rollback, with every clip at its time](site/media/gallery-en.webp)

## Install

Windows 10 or 11, 64-bit. Download `Rollback-Setup.exe` from the [latest release](https://github.com/Alegzandr/rollback/releases/latest), or run this in PowerShell:

```
irm https://github.com/Alegzandr/rollback/releases/latest/download/install.ps1 | iex
```

## What it does

- Records the screen all the time with OBS's library, in memory unless you choose the disk, and writes a clip when you press the key.
- Picks the best encoder of your graphics card: AV1, then HEVC, then H.264.
- Cuts a clip down to the right moment without encoding it again.
- Exports a file ready for Discord, YouTube, TikTok or X, with your voice in it.
- Deletes one clip or many at once, with a way back.
- Keeps clips under a maximum space, through the recycle bin, and never removes a favorite.
- Costs a game as many frames as OBS does with the same settings: [the measures](docs/performance.md).
- Closing the window ends the whole interface. Only the engine stays, with its icon next to the clock.

## Repository

| Folder | Content |
|---|---|
| [`engine`](engine/README.md) | Recording, in Rust |
| [`services`](services/README.md) | The library of clips, embedded in the engine |
| [`ui`](ui/README.md) | The window, in Electron and React |
| [`packaging`](packaging/README.md) | Installer, updates and releases |
| [`site`](site/README.md) | The website and its documentation |
| `brand` | The logo |
| [`docs`](docs) | How it works and why |

- [Architecture](docs/architecture.md): the processes, the library and the rules that hold everywhere
- [Recording](docs/recording.md): the buffer, the codecs, the sound and exclusive fullscreen
- [Design](docs/design.md): colors, type, components and movement
- [Performance](docs/performance.md) and [interface budgets](docs/interface-budgets.md): what was measured, and on which PC
- [Contributing](CONTRIBUTING.md): build, test and send a change

## License

[GPL-3.0-or-later](LICENSE), as required by OBS and libobs-rs. Rollback is not made or endorsed by the OBS project.
