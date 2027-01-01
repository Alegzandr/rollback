# Contributing

Report a problem in the [issues](https://github.com/Alegzandr/rollback/issues), with `engine.log` and `obs.log` from `%LOCALAPPDATA%\Rollback\logs`. The logs hold the names of the programs that were in front and the path of your folders: read them first.

Read [docs/architecture.md](docs/architecture.md) before a change: it holds the rules that every part follows.

## Build

Each folder says how to build it: [`engine`](engine/README.md#build), [`services`](services/README.md#work-on-it), [`ui`](ui/README.md#work-on-it), [`site`](site/README.md). Recording needs Windows. The interface and the services also run on Linux.

## Before a pull request

| Changed | Run |
|---|---|
| `engine` | `cargo fmt --check` and `./check.sh --all-targets -- -D warnings` |
| `services` | `cargo fmt --check`, `cargo test` |
| `ui` | `npm run build`, `npm test` |
| `site` | `node site/build.mjs` |

CI then records real clips on Windows, installs Rollback and updates it.

## Rules

- Everything is in English: code, comments, logs, documentation and commits. French only appears in the files that hold the French texts.
- A dependency needs a reason, above all in the interface, where React is the only one.
- A figure in the documentation was measured, and says on which PC.
- A game joins `engine/no-game-capture.txt` with an official source.
- Publishing a version is described in [`packaging`](packaging/README.md#release).
