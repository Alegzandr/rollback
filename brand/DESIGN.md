# DESIGN.md

Calm, dense, readable. UI recedes, data stands out. When unsure: go plainer.

## Core rules
1. Neutrals everywhere, ONE accent. Accent only on: primary action, active item, key figure.
2. 1px borders or whitespace to separate. No shadows except popovers/modals.
3. Small text, sharp hierarchy: 13px body, 12px muted labels, large bold figures.

## Tokens
No hardcoded color, size, radius or spacing in components. One theme, dark: players live in the dark.

```css
:root {
  --accent: #FFDD14;            /* Rollback yellow, from the logo */
  --accent-hover: #F0CD00;
  --accent-pressed: #DDBC00;
  --accent-soft: color-mix(in srgb, var(--accent) 18%, transparent);
  --on-accent: #14161A;         /* never white on yellow */
  --focus: #FFDD14;

  --canvas: #0E0F12;            /* page bg */
  --surface: #16181D;           /* cards, sidebar, tables */
  --surface-muted: #1D2026;     /* table head, selected item */
  --hover: #282C35;             /* anything a click acts on, under the mouse */
  --pressed: #1F2229;           /* the same, while it is pressed */
  --border: #272A31;
  --border-strong: #353942;     /* inputs */
  --text: #ECEEF1;
  --text-muted: #A0A6B1;
  --text-subtle: #8B919D;

  --success: #4CC38A; --success-soft: rgba(23,128,74,.18);
  --danger: #FF7F78;  --danger-soft: rgba(200,50,43,.18);
  --warning: #F5A04C; --warning-soft: rgba(168,100,0,.20);

  --radius-sm: 6px;             /* badges, tags */
  --radius: 8px;                /* buttons, inputs, cards */
  --radius-lg: 12px;            /* popovers, modals */
  --shadow-pop: 0 8px 24px rgba(0,0,0,.5);

  --fast: 120ms;                /* an answer: color, fading, pressing */
  --short: 180ms;               /* something small that moves */
  --long: 320ms;                /* something large that moves */
  --land: cubic-bezier(.2, .8, .2, 1); /* starts fast, lands softly */

  --s1: 4px; --s2: 8px; --s3: 12px; --s4: 16px; --s5: 24px; --s6: 32px; --s7: 48px;
}
```

Accent: yellow, only as a fill, a bar or an outline.

## Type
Mona Sans, single family, bundled with the app (SIL Open Font License). Plain and wide on purpose: the ROLLBACK lettering is the only drawn one, the text never imitates it. Fallback: Segoe UI. Numbers: the plain proportional figures of the font, never `tabular-nums`. Its fixed-width figures bring a slashed zero and a 1 with feet, and look like a terminal. Where a number changes live, its box keeps the width of its longest value, so nothing around it moves.

Four weights, a little lighter than usual: light text on dark looks bolder than it is.

| Weight | Value | For |
| --- | --- | --- |
| regular | 380 | text, help |
| medium | 500 | controls, navigation, names, times, labels |
| title | 600 | titles and key figures: size already sets them apart |
| strong | 660 | the primary button, an alert |

An active or selected item keeps its weight: color, background and accent bar say it. Nothing moves when it changes.

The ROLLBACK wordmark is a drawing (SVG), never typed in a font. Use it only next to the logo.

- Page title: 20/28, title
- Section/card title: 15/22, title
- Body, table cells: 13/20, regular
- Label (KPI, field, column head): 12/16, medium, `--text-muted`
- KPI figure: 24/32, title, `--text` or `--accent`
- Meta, help: 12/16, regular, `--text-subtle`

Max size 20px outside KPI figures. No italics. No uppercase (optional exception: KPI labels, 11px, tracking .04em).

## Layout
- Shell: sidebar 220px + content. Page bg `--canvas`; content in `--surface` cards with `--border`.
- Content: padding 32px, max-width 1280px, 16px between cards, 24px between sections.
- List page order, fixed: title, KPIs (max 4), toolbar (search, filters, primary action), table.
- One primary action per screen, top right or toolbar end.
- Sidebar: `--surface`, right border, logo top, profile + logout bottom. Item: 18px icon + 13px label, 36px high. Active: `--accent-soft` bg, 3px accent bar left.
- More than 8 top-level modules: replace sidebar with top nav (icon above label, accent underline on active).

## Components
- KPI card: muted label, bold figure below, 16px padding. Optional delta badge right of figure. No icon, no colored bg.
- Table: head 12px/medium muted, 36px high. Rows 48px (40px compact), horizontal `--border` separators only, no zebra. Hover `--surface-muted`, whole row clickable. Text left, numbers right, empty value = muted dash. Status = badge, never raw colored text. Card header: title + count badge left, search right.
- Button: 36px high, `--radius`, 13px/medium, optional 16px icon left. Primary: accent bg. Secondary: surface bg + `--border-strong`. Ghost: no bg/border, `--hover` bg under the mouse, like Secondary. Destructive: danger text; solid danger only in confirm modal.
- Input: 36px high, `--border-strong`, `--radius`, 12px label above. Focus: `--focus` border + `0 0 0 3px var(--accent-soft)`. Search: leading icon, specific placeholder.
- Filters: row of quiet selects (label + chevron) under search. Periods: segmented control. Active filter: removable tag.
- Badge: 20px high, `--radius-sm`, 11px/medium, soft bg + same-hue text. Neutral: `--surface-muted` + `--text-muted`.
- Popover/menu: surface, `--radius-lg`, `--shadow-pop`, border. Menu item: icon in muted square, 13px/medium title, 12px muted description.
- Charts: accent + two grays (#4B4F58, #B4B8C0). No rainbow, faint or no grid, direct value labels, square-dot legend on top.
- Icons: Lucide only, 1.5px stroke, 16 or 18px, `--text-muted`.

## States
Every screen handles all four:
- Loading: content-shaped skeletons, no full-page spinner.
- Empty: one sentence on what to do + primary action.
- Error: plain language, no technical code, retry button.
- Success: toast bottom right, 4s.

## Movement
Rollback decides for the player: it must look sure of itself. Nothing blinks, nothing jumps, nothing waits without saying so.

- Answer at once. What the user changes shows before the engine confirms it, and comes back if the engine refuses. Everything that can be clicked reacts to being pressed.
- Never empty. A screen comes with what is already known, and a picture stays until the next one can replace it. Only a picture that was never seen fades in.
- Everything moves on the same beat: the durations and the curve above, nothing else. What belongs together moves together.
- A movement says where things come from. The picture of a clip grows from the gallery to the re-cut screen and goes back to its place. A new clip pushes the reel from the right, the way the chevrons of the logo go. The accent bar of the menu slides to the entry.
- A movement starts when it can be seen: the window comes first, with its pictures, then the reel slides in.
- A movement never holds anyone: a click, a key or the wheel ends it. Nothing loops. All of it stops with the reduced motion setting of Windows.
- Something that takes more than 250ms says that it goes on. Under that, no message flashes.

## Content
- Short domain labels. Button = verb. Page title = noun of what is shown.
- Format numbers, currency and dates in the UI locale.
- Realistic demo data, never lorem ipsum.

## Never
- Gradients, glassmorphism, glow, card shadows.
- Second accent, or accent as decoration.
- Cards inside cards.
- Radius > 12px; mixing pill and square buttons.
- Centered text in tables or forms.
- Colored icons, illustrations, emoji.
- Hero sections, oversized titles, marketing subtitles.
- Any value outside tokens.

## Pre-ship check
- One primary action per screen.
- Accent only where allowed.
- All spacing multiples of 4px.
- Numeric columns right-aligned, proportional figures.
- Four states implemented.
- Text contrast >= 4.5:1, visible keyboard focus.
- Readable at 1280px; table scrolls horizontally below.
