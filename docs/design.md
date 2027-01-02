# Design

The look of the app. The website takes its colors from here, not its density.

Calm, dense, readable. UI recedes, data stands out. When unsure: go plainer.

## Core rules
1. Neutrals everywhere, ONE accent. Accent only on: primary action, active item, selection.
2. 1px borders or whitespace to separate. No shadows except popovers/modals.
3. Small text, sharp hierarchy: 13px body, 12px muted labels, larger titles.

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
  --surface: #16181D;           /* cards, title bar, lists */
  --surface-muted: #1D2026;     /* selected item */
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

  --radius-sm: 6px;             /* small buttons, pictures */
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
| title | 600 | titles: size already sets them apart |
| strong | 660 | the primary button, an alert |

An active or selected item keeps its weight: color, background and accent bar say it. Nothing moves when it changes.

The ROLLBACK wordmark is a drawing (SVG), never typed in a font. Use it only next to the logo.

- Page title: 20/28, title
- Section/card title: 15/22, title
- Body, rows: 13/20, regular
- Label, meta, help: 12/16, `--text-muted`

No italics. No uppercase.

## Layout
- Title bar, 56px: logo, then Clips, Favorites and Settings, then the space used. Active entry: `--text` with a 3px accent bar under it. The whole width below goes to the clips.
- The re-cut screen replaces the menu with the name of the clip.
- Page bg `--canvas`, `--surface` cards with `--border`, 32px on the sides, 24px between sections.
- The pictures of the clips come first, the controls stay around them.
- One primary action per screen.

## Components
- Button: 36px high, `--radius`, 13px/medium, optional 16px icon left. Primary: accent bg. Secondary: surface bg + `--border-strong`. Ghost: no bg/border, `--hover` bg under the mouse, like Secondary. Destructive: danger text, solid danger only in a dialog that confirms.
- Select: 36px high, chevron 12px from the edge like the text, `--border-strong`, `--radius`. Only shown when there is something to choose.
- Segmented control: 28px buttons in a bordered box, one `--surface-muted` background that slides to the choice.
- Slider: 4px track, 16px round thumb, filled up to the thumb in `--text`.
- Timeline of the re-cut screen: the selection is yellow, with a handle at each end. The playhead is white with a dark outline, over everything, and its head stands above the strip, where no handle covers it.
- List: text left, numbers right, horizontal `--border` separators only, no zebra. The whole row is clickable.
- Banner: one line above the gallery, `--warning-soft`, with the action that fixes it.
- Order, the same in every row and every menu: what the screen is for first, then export and edit elsewhere, favorite, open folder, and delete last, set apart where there is room. What changes the view comes before what leaves the app. In a dialog, cancel on the left and the answer on the right. The Tab key follows the screen.
- Actions of a clip: adjust, favorite, delete, the same on every clip. A clip too narrow for them opens under the mouse. Under small pictures, they only show under the mouse.
- Selection: a box in the corner of the picture, under the mouse. Once a clip is picked, a click picks too, and the bar above the gallery becomes the one of the selection. Ctrl, Shift, Ctrl + A and Escape work as in Windows. Shift takes what the screen shows between the two clips.
- Right click: a short menu on a clip, on the selection or on the video, only with what the app does elsewhere. It follows the arrows.
- Notice: a narrow card at the bottom right, 232px wide: icon and title, one line of help, then its buttons, one under the other. One at a time. What scrolls can always end above it. On the re-cut screen, it stays above the timeline.
- Popover, menu, dialog: surface, `--radius-lg`, `--shadow-pop`, border.
- Icons: Lucide only, 1.5px stroke, 16 or 18px.

## States
Every screen handles all four:
- Loading: content-shaped skeletons, no full-page spinner.
- Empty: one sentence on what to do + primary action.
- Error: plain language, no technical code, retry button.
- Success: what shows by itself is not said. The notice is for the rest: what can be undone and is easy to regret, what went on out of sight, what failed.
- Undone: the same card offers to redo, from the same place. Ctrl + Z and Ctrl + Y do it too, also for what was not said, such as a star. In the re-cut screen, they leave the other clips alone. A star taken off in Favorites is said: its clip leaves the screen.
- A notice carries what comes next when there is something: undo, open the folder, export, try again. One button, two at most, and never one that the screen already shows.
- A notice leaves after 10 seconds, never under the mouse. A failure stays until it is closed.
- Confirm: only what would be lost for good or was protected, such as a favorite, or an export that quitting would stop. The button says what it does, and Escape cancels. Everything else is undone, not asked.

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
- English and French, like Windows. Numbers and dates follow that language, and a layout holds with the longer text.
- Realistic demo data, never lorem ipsum.

## Never
- Gradients, glassmorphism, glow, card shadows.
- Second accent, or accent as decoration.
- Cards inside cards.
- Radius > 12px; mixing pill and square buttons.
- Centered text in lists or forms.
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
- Readable at the smallest size of the window.
