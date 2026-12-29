# DESIGN.md

Calm, dense, readable. UI recedes, data stands out. When unsure: go plainer.

## Core rules
1. Neutrals everywhere, ONE accent. Accent only on: primary action, active item, key figure.
2. 1px borders or whitespace to separate. No shadows except popovers/modals.
3. Small text, sharp hierarchy: 13px body, 12px muted labels, large bold figures.

## Tokens
No hardcoded color, size, radius or spacing in components.

```css
:root {
  --accent: #FFDD14;            /* Rollback yellow, from the logo */
  --accent-hover: #F0CD00;
  --accent-soft: #FFF6C2;
  --on-accent: #14161A;         /* never white on yellow */
  --focus: #14161A;             /* yellow is invisible on white */

  --canvas: #F7F8FA;            /* page bg */
  --surface: #FFF;              /* cards, sidebar, tables */
  --surface-muted: #F3F4F6;     /* table head, selected item */
  --hover: #E9EBEF;             /* anything a click acts on, under the mouse */
  --border: #E6E8EC;
  --border-strong: #D3D7DE;     /* inputs */
  --text: #14161A;
  --text-muted: #5E6470;
  --text-subtle: #6B717C;

  --success: #17804A; --success-soft: #E7F6EE;
  --danger: #C8322B;  --danger-soft: #FDECEA;
  --warning: #965900; --warning-soft: #FDF3E1;

  --radius-sm: 6px;             /* badges, tags */
  --radius: 8px;                /* buttons, inputs, cards */
  --radius-lg: 12px;            /* popovers, modals */
  --shadow-pop: 0 8px 24px rgba(20,22,26,.10);

  --s1: 4px; --s2: 8px; --s3: 12px; --s4: 16px; --s5: 24px; --s6: 32px; --s7: 48px;
}

[data-theme="dark"] {
  --canvas: #0E0F12;
  --surface: #16181D;
  --surface-muted: #1D2026;
  --border: #272A31;
  --border-strong: #353942;
  --text: #ECEEF1;
  --text-muted: #A0A6B1;
  --text-subtle: #8B919D;
  --focus: #FFDD14;
  --success: #4CC38A; --danger: #FF7F78; --warning: #F5A04C;
  --accent-soft: color-mix(in srgb, var(--accent) 18%, transparent);
  --success-soft: rgba(23,128,74,.18);
  --danger-soft: rgba(200,50,43,.18);
  --warning-soft: rgba(168,100,0,.20);
  --shadow-pop: 0 8px 24px rgba(0,0,0,.5);
}
```

Accent: yellow, only as a fill, a bar or an outline. Light theme: never as text, key figures stay in `--text`.

## Type
Mona Sans, single family, bundled with the app (SIL Open Font License). Plain and wide on purpose: the ROLLBACK lettering is the only drawn one, the text never imitates it. Fallback: Segoe UI. Numbers: `tabular-nums`.

Four weights, a little lighter in dark theme, where light text looks bolder than it is:

| Weight | Light | Dark | For |
| --- | --- | --- | --- |
| regular | 400 | 380 | text, help |
| medium | 520 | 500 | controls, navigation, names, times, labels |
| title | 620 | 600 | titles and key figures: size already sets them apart |
| strong | 680 | 660 | the primary button, an alert |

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

Transitions: 120-150ms ease-out, color and opacity only. One exception: the reel of the gallery slides in from the right, 32px in 320ms, the way the chevrons of the logo go.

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
- Numeric columns right-aligned, `tabular-nums`.
- Four states implemented.
- Text contrast >= 4.5:1, visible keyboard focus.
- Readable at 1280px; table scrolls horizontally below.
