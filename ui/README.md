# Interface

The window of Rollback: gallery, re-cut and settings. Electron, React and Vite. It displays and sends orders: files, database and FFmpeg belong to the engine, reached through a named pipe (see [`services`](../services/README.md)).

Closing or minimizing the window ends every process, and so does quitting Rollback. The state of the screen is kept by the engine, so the next launch opens where the last one stopped. Only the place and the size of the window are kept here, in `window.json`.

| Folder | Role |
|---|---|
| `src/main` | The window, the pipe, `rollback://app/`, which serves the page, the clips and the previews, and handing a clip over to SelfCut |
| `src/renderer` | The page. `recut/` is loaded right after the gallery |
| `src/shared` | The types of the messages |
| `scripts` | Packaging and budgets |

The colours, sizes and rules come from [docs/design.md](../docs/design.md). English and French follow the language of Windows: a text missing from one of them does not compile.

## Work on it

```text
npm install && node node_modules/electron/install.js
cd ../services && cargo run --example standalone -- /tmp/data /path/to/clips /tmp/pipe
ROLLBACK_PIPE=/tmp/pipe npm run build && ROLLBACK_PIPE=/tmp/pipe npm start
```

`ROLLBACK_SELFCUT=https://localhost:4321/app/` sends clips to that copy of SelfCut instead of the one online.

`npm test` checks the logic. `npm run package` makes `out/interface`, the folder that is installed as `ui`. `scripts/budgets.mjs` then drives that folder like a player would, and measures every budget of [docs/interface-budgets.md](../docs/interface-budgets.md).
