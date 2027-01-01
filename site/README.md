# Website

https://rollback.alegzandr.com/, in English and French: one page to present Rollback, one for its documentation. Plain HTML written by `build.mjs`, without any dependency.

```
node site/build.mjs     # writes site/dist
```

- `text/en.mjs` and `text/fr.mjs` hold every text, with the same keys. A missing one fails the build.
- `src` holds the style and the script. The colors come from [docs/design.md](../docs/design.md), its rules on density are for the app only.
- `media` holds the films and the pictures of the app, recorded in its real interface with footage of Overwatch 2 and Dota 2, published under free licenses by the players who filmed it. The footer credits them, as their licenses ask: keep it in step with what is shown. `hero`, `editor` and `gallery` each come in both languages, as AV1, H.264 and a small H.264 for phones, with a still picture. Record them again when the look of the app changes.

`engine/no-game-capture.txt`, the games that the game capture never enters, is published as it is: installed copies read https://rollback.alegzandr.com/no-game-capture.txt. Never move that address.

A push to `main` that touches `site`, that list or `brand/logo` puts it online, through `.github/workflows/site.yml`.

Two rules for the texts: promise nothing on behalf of an anti-cheat, and give no figure that nobody measured. Those of the documentation come from [docs/performance.md](../docs/performance.md), with the PC that gave them next to them. The home page has none.
