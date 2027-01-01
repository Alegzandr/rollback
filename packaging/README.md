# Installation and updates

Rollback is packaged by [Velopack](https://velopack.io), for the current user and without administrator rights.

```
irm https://github.com/Alegzandr/rollback/releases/latest/download/install.ps1 | iex
```

| Folder in `%LOCALAPPDATA%` | Content |
|---|---|
| `RollbackApp\current` | `Rollback.exe`, the parts of OBS it uses, `ffmpeg.exe`, `ui\Rollback-UI.exe` and `licenses`. Replaced as a whole by an update: never write there. |
| `RollbackApp\packages` | The installed package, which the next difference is applied to |
| `Rollback` | Settings, logs and data. Kept by updates and by the uninstall. |

The installer adds Rollback to the Start menu and to the programs that start with Windows. That second one can be turned off in the settings of Rollback or of Windows, which share the same switch, and updates keep the choice. Started this way, Rollback only shows its icon next to the clock.

## When an update is applied

`engine/src/update.rs` looks at `releases/latest` when Rollback starts, then every 6 hours. It downloads the difference with the installed version when there is one, or the whole package. Restarting empties the buffer, so it only happens:

- when Rollback starts, if the update was downloaded before,
- in the first 2 minutes, while the buffer is still nearly empty,
- once nobody touched the PC for longer than the buffer lasts, 10 minutes at least,
- after a click on "Update" in the tray menu.

Never while something covers the screen, during a save or, unless the user asked, while the interface is open. A game in a window, played with a controller only for that long, is the known exception: Windows does not count controllers as activity.

A version that cannot be applied is dropped until the next launch.

## Release

1. Set the version in `engine/Cargo.toml` and `ui/package.json`, and in their lock files, in a pull request.
2. Wait for the `release` workflow to be green on `main`: it installs the packages, updates them and removes them for real.
3. On GitHub, open [Actions, release](https://github.com/Alegzandr/rollback/actions/workflows/release.yml), click "Run workflow" on `main`, tick "Publish" and confirm. Or push the tag by hand: `git tag v0.1.0 && git push origin v0.1.0`.

Nothing else is manual. The workflow builds, refuses OBS files that the OBS Project did not sign, seals the package with its checksums before any test runs, publishes the release with its notes, then installs the release before it and checks that it updates itself to the new one from GitHub. A version such as `0.2.0-rc.1` is published as a pre-release, which installed copies ignore.

Installed copies only go up. To stop a bad version from spreading, `gh release edit v0.1.1 --prerelease` hides it, then the next version fixes it for those who have it.

Two settings of the repository protect every installed copy, as nothing is signed: a tag ruleset that forbids moving or deleting `v*`, and an environment named `release` limited to `main` and to `v*` tags.

## Not signed

A certificate costs money. An installer downloaded with a browser triggers SmartScreen: "More info", then "Run anyway". Smart App Control, when it is on, blocks Rollback altogether. The command above is expected to avoid SmartScreen, which has not been verified on a PC. `SHA256SUMS` and `gh attestation verify Rollback-Setup.exe --repo Alegzandr/rollback` tell whether a file comes from this repository.
