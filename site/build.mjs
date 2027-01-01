// Writes the whole site to dist/: two languages, two pages each. Node and nothing else.
//   node site/build.mjs

import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import en from './text/en.mjs';
import fr from './text/fr.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const dist = join(here, 'dist');
const SITE = 'https://rollback.alegzandr.com/';
const REPOSITORY = 'https://github.com/Alegzandr/rollback';
const DOWNLOAD = `${REPOSITORY}/releases/latest/download/Rollback-Setup.exe`;
const COMMAND = `irm ${REPOSITORY}/releases/latest/download/install.ps1 | iex`;

/** Same keys and same lengths in both languages, or the build stops. */
function compare(a, b, path) {
  if (typeof a !== typeof b) throw new Error(`${path} is missing in one language`);
  if (typeof a !== 'object') return;
  const [left, right] = [Object.keys(a), Object.keys(b)];
  const alone = [...left.filter((key) => !(key in b)), ...right.filter((key) => !(key in a))];
  if (alone.length) throw new Error(`${path}.${alone[0]} is missing in one language`);
  for (const key of left) compare(a[key], b[key], `${path}.${key}`);
}
compare(en, fr, 'text');

/** French puts a space before these signs, which must not start a line. Nor must a unit. */
const spaced = (value) => {
  if (typeof value === 'string') return value.replace(/ ([?!:»])/g, '\u00a0$1').replace(/« /g, '«\u00a0').replace(/(\d) (?=(h|s|Go|dernières|heures|images|minutes?|secondes)\b)/g, '$1\u00a0').replace(/GPL 3/g, 'GPL\u00a03');
  if (Array.isArray(value)) return value.map(spaced);
  return Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, spaced(inner)]));
};

const LANGUAGES = [
  { t: en, folder: '' },
  { t: spaced(fr), folder: 'fr/' },
];

const attribute = (text) => text.replaceAll('&', '&amp;').replaceAll('"', '&quot;');

/** A title, broken where the text says so. */
const lines = (text) => text.split('|').map((line) => `<span>${line}</span>`).join(' ');

const command = (t) => `<div class="command"><code>${COMMAND}</code><button type="button" class="copy" data-copied="${t.get.copied}">${t.get.copy}</button></div>`;

const shot = (root, t, name, alt, [width, height] = [1280, 820], lazy = true) =>
  `<img class="shot" src="${root}media/${name}-${t.lang}.webp" alt="${attribute(alt)}" width="${width}" height="${height}"${lazy ? ' loading="lazy"' : ''}>`;

/** The app at work, recorded in the real interface. The still picture stands in for it until it plays. */
const film = (root, t, name, alt, lazy = true) => `<div class="film">
<video poster="${root}media/${name}-${t.lang}.webp" width="1280" height="820" muted loop playsinline preload="${lazy ? 'none' : 'auto'}" aria-label="${attribute(alt)}">
<source src="${root}media/${name}-${t.lang}-small.mp4" type="video/mp4" media="(max-width: 700px)">
<source src="${root}media/${name}-${t.lang}.webm" type='video/webm; codecs="av01.0.09M.08"'>
<source src="${root}media/${name}-${t.lang}.mp4" type="video/mp4">
</video>
<button type="button" class="pause" data-play="${t.hero.play}" data-pause="${t.hero.pause}" aria-label="${t.hero.play}"></button>
</div>`;

function page({ t, folder }, kind, body) {
  const inner = kind === 'docs' ? 'docs/' : '';
  const root = '../'.repeat((folder + inner).split('/').length - 1) || './';
  const home = root + folder;
  const languages = LANGUAGES.map(({ t: { lang, name }, folder: to }) =>
    `<a href="${root}${to}${inner}" lang="${lang}" hreflang="${lang}" data-language="${lang}"${lang === t.lang ? ' aria-current="true"' : ''}>${name}</a>`).join('');
  const title = kind === 'docs' ? t.docs.title : t.title;
  const description = kind === 'docs' ? t.docs.description : t.description;
  const link = (language) => SITE + language.folder + inner;
  // The first visit follows the browser, then the choice made here stays.
  const follow =
    folder === ''
      ? `<script>try{if((localStorage.language||navigator.language).startsWith('fr'))location.replace('${root}fr/${inner}'+location.hash)}catch{}</script>`
      : '';
  return `<!DOCTYPE html>
<html lang="${t.lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
${follow}
<meta name="description" content="${attribute(description)}">
<link rel="canonical" href="${link({ folder })}">
${LANGUAGES.map((language) => `<link rel="alternate" hreflang="${language.t.lang}" href="${link(language)}">`).join('\n')}
<link rel="alternate" hreflang="x-default" href="${SITE}${inner}">
<meta property="og:type" content="website">
<meta property="og:title" content="${attribute(title)}">
<meta property="og:description" content="${attribute(description)}">
<meta property="og:url" content="${link({ folder })}">
<meta property="og:image" content="${SITE}media/card-${t.lang}.jpg">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#0E0F12">
<link rel="icon" href="${root}media/icon.svg" type="image/svg+xml">
<link rel="preload" href="${root}mona-sans-latin.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${root}style.css">
</head>
<body class="${kind}">
<a class="skip" href="#content">${t.skip}</a>
<header class="top wide">
<a class="brand" href="${home}" aria-label="${t.nav.home}"><img src="${root}media/chevrons.svg" alt="" width="40" height="40"><img src="${root}media/wordmark.svg" alt="" width="152" height="28"></a>
<nav>
<a href="${home}docs/"${kind === 'docs' ? ' aria-current="page"' : ''}>${t.nav.docs}</a>
<a class="button small roomy" href="${DOWNLOAD}">${t.nav.download}</a>
</nav>
</header>
<main id="content">
${body(t, root, home)}
</main>
<footer class="wide">
<div class="links">
<nav><a href="${home}docs/">${t.nav.docs}</a><a href="${REPOSITORY}" target="_blank" rel="noopener">${t.nav.source}</a><a href="${REPOSITORY}/releases">${t.nav.download}</a></nav>
<button class="language" type="button" aria-haspopup="dialog" aria-label="${t.language.title}, ${t.name}" hidden><svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/></svg>${t.name}</button>
<noscript>${languages}</noscript>
</div>
<p>${t.footer.credits}</p>
<p>${t.footer.legal}</p>
</footer>
<dialog class="languages" aria-labelledby="languages">
<h2 id="languages">${t.language.title}</h2>
${languages}
<form method="dialog"><button aria-label="${t.language.close}"></button></form>
</dialog>
<script src="${root}site.js"></script>
</body>
</html>
`;
}

const points = (list) => `<dl>${list.map(([name, text]) => `<div><dt>${name}</dt><dd>${text}</dd></div>`).join('')}</dl>`;

const landing = (t, root, home) => `
<section class="hero">
<div class="field" aria-hidden="true"><svg viewBox="0 0 100 100" preserveAspectRatio="none"><path d="M100 0 0 50l100 50z"/></svg></div>
<div class="wide pitch">
<div class="words">
<h1>${t.hero.title.map((line) => `<span>${line}</span>`).join(' ')}</h1>
<p>${t.hero.text}</p>
<a class="button" href="${DOWNLOAD}">${t.hero.button}</a>
<small>${t.hero.small}</small>
</div>
${film(root, t, 'hero', t.hero.video, false)}
</div>
</section>

<section class="mix">
${t.mix.map((part) => `<div><h2>${part.title}</h2><p>${part.text}</p></div>`).join('\n')}
</section>

<section class="wide show flip">
<h2>${lines(t.adjust.title)}</h2>
<p>${t.adjust.text}</p>
${film(root, t, 'editor', t.adjust.image)}
${points(t.adjust.points)}
</section>

<section class="white">
<div class="wide show">
<h2>${lines(t.gallery.title)}</h2>
<p>${t.gallery.text}</p>
${film(root, t, 'gallery', t.gallery.image)}
</div>
</section>

<section class="wide choices">
<h2>${lines(t.choices.title)}</h2>
<p>${t.choices.text}</p>
<dl>${t.choices.rows.map(([name, value, why]) => `<div><dt>${name}</dt><dd><strong>${value}</strong><span>${why}</span></dd></div>`).join('')}</dl>
</section>

<section class="wide measured">
<h2>${lines(t.measured.title)}</h2>
<p>${t.measured.text}</p>
<dl>${t.measured.figures.map(([figure, what]) => `<div><dt>${figure.replace('<', '&lt;')}</dt><dd>${what}</dd></div>`).join('')}</dl>
<p class="note">${t.measured.note} <a href="${home}docs/#cost">${t.measured.link}</a></p>
</section>

<section class="halves">
<div><h2>${lines(t.quiet.title)}</h2>${points(t.quiet.points)}</div>
<div><h2>${lines(t.safe.title)}</h2>${points(t.safe.points)}<a href="${home}docs/#anti-cheat">${t.safe.link}</a></div>
</section>

<section class="get" id="download">
<div class="wide">
<div class="last"><h2>${lines(t.get.title)}</h2><img src="${root}media/chevrons-black.svg" alt="" width="40" height="40" loading="lazy"></div>
<div class="ways">
<p><a class="button dark" href="${DOWNLOAD}">${t.get.button}</a><small>${t.get.small}</small></p>
<div><span>${t.get.or}</span>${command(t)}</div>
</div>
<p class="note">${t.get.warning} <a href="${home}docs/#warning">${t.get.link}</a></p>
</div>
</section>`;

const docs = (t, root) => {
  const fill = (html) =>
    html
      .replaceAll('{download}', DOWNLOAD)
      .replaceAll('{issues}', `${REPOSITORY}/issues`)
      .replace('{command}', command(t))
      .replace('{adjust}', shot(root, t, 'editor', t.adjust.image))
      .replace('{gallery}', shot(root, t, 'gallery', t.gallery.image));
  const list = t.docs.sections.map(([id, name]) => `<a href="#${id}">${name}</a>`).join('');
  return `<div class="wide manual">
<nav class="contents" aria-label="${t.docs.contents}">${list}</nav>
<article>
<h1>${t.docs.heading}</h1>
<p class="intro">${t.docs.intro}</p>
${t.docs.sections.map(([id, name, html]) => `<section id="${id}"><h2>${name}</h2>${fill(html)}</section>`).join('\n')}
</article>
</div>`;
};

rmSync(dist, { recursive: true, force: true });
const write = (path, text) => {
  mkdirSync(dirname(join(dist, path)), { recursive: true });
  writeFileSync(join(dist, path), text);
};
for (const language of LANGUAGES) {
  write(`${language.folder}index.html`, page(language, 'home', landing));
  write(`${language.folder}docs/index.html`, page(language, 'docs', docs));
}
cpSync(join(here, 'src'), dist, { recursive: true });
cpSync(join(here, 'media'), join(dist, 'media'), { recursive: true });
const logo = join(here, '..', 'brand', 'logo');
for (const [from, to] of [['rollback-color', 'chevrons'], ['rollback-black', 'chevrons-black'], ['wordmark-white', 'wordmark'], ['app-icon-small', 'icon']])
  cpSync(join(logo, `${from}.svg`), join(dist, 'media', `${to}.svg`));

// Installed copies of Rollback read it. The same rules as in engine/src/exclusions.rs.
const list = readFileSync(join(here, '..', 'engine', 'no-game-capture.txt'), 'utf8');
const programs = list.split('\n').map((line) => line.split('#')[0].trim()).filter(Boolean);
const wrong = programs.find((program) => !/^[^/\\<>]+\.exe$/i.test(program));
if (!programs.length || wrong) throw new Error(`no-game-capture.txt: ${wrong ?? 'nothing in it'}`);
write('no-game-capture.txt', list);

const urls = LANGUAGES.flatMap(({ folder }) => ['', 'docs/'].map((inner) => SITE + folder + inner));
write('sitemap.xml', `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls.map((url) => `<url><loc>${url}</loc></url>`).join('\n')}
</urlset>
`);
write('robots.txt', `User-agent: *\nAllow: /\nSitemap: ${SITE}sitemap.xml\n`);
console.log(`${urls.length} pages in ${dist}`, readFileSync(join(dist, 'index.html')).length, 'bytes for the first one');
