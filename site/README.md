# Website

https://rollback.alegzandr.com/, in English and French: one page to present Rollback, one for its documentation. Plain HTML written by `build.mjs`, without any dependency.

```
node site/build.mjs     # writes site/dist
```

- `text/en.mjs` and `text/fr.mjs` hold every text, with the same keys. A missing one fails the build.
- `src` holds the style and the script. The colors come from `brand/DESIGN.md`, its rules on density are for the app only.
- `media` holds real pictures of the app and of two free and open source games, SuperTuxKart and Red Eclipse. Take the ones of the app again when its look changes.

`engine/no-game-capture.txt`, the games that the game capture never enters, is published as it is: installed copies read https://rollback.alegzandr.com/no-game-capture.txt. Never move that address.

A push to `main` that touches `site`, that list or `brand/logo` puts it online, through `.github/workflows/site.yml`.

Two rules for the texts: promise nothing on behalf of an anti-cheat, and give no figure that nobody measured.
