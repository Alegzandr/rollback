// Moves from a screen to the next one. The page is never empty in between: the browser keeps the
// picture of the old screen until the new one is drawn.

import { flushSync } from 'react-dom';

const calm = window.matchMedia('(prefers-reduced-motion: reduce)');
let current: ViewTransition | null = null;

// A player who is already further does not wait for the end.
for (const event of ['pointerdown', 'keydown', 'wheel']) {
  window.addEventListener(event, () => current?.skipTransition(), { capture: true, passive: true });
}

/** The picture of a clip in the gallery, when it is on the screen. */
function pictureOf(clip: number): HTMLElement | null {
  const picture = document.querySelector<HTMLElement>(`[data-clip="${clip}"] .thumbnail`);
  if (!picture) return null;
  const { top, bottom } = picture.getBoundingClientRect();
  return bottom > 0 && top < window.innerHeight ? picture : null;
}

/** The picture of the clip grows from the gallery to the re-cut screen, or goes back to its place.
 * `ready`: what the new screen needs, which never holds the change for long. */
export function morph(way: 'open' | 'close', clip: number, change: () => void, ready?: Promise<unknown>): void {
  if (calm.matches || document.hidden) {
    change();
    return;
  }
  const from = way === 'open' ? pictureOf(clip) : null;
  if (from) from.style.viewTransitionName = 'clip';
  let to: HTMLElement | null = null;
  const root = document.documentElement;
  root.dataset.way = way;
  const transition = document.startViewTransition(async () => {
    await ready;
    if (from) from.style.viewTransitionName = '';
    flushSync(change);
    to = way === 'close' ? pictureOf(clip) : null;
    if (to) to.style.viewTransitionName = 'clip';
  });
  current = transition;
  // Skipped: the change itself is done anyway.
  transition.ready.catch(() => {});
  void transition.finished.finally(() => {
    if (to) to.style.viewTransitionName = '';
    if (current !== transition) return;
    current = null;
    delete root.dataset.way;
  });
}

/** Clips leave the gallery, or come back: the others take their new place in one soft step. */
export function fade(change: () => void): void {
  if (calm.matches || document.hidden) {
    change();
    return;
  }
  const transition = document.startViewTransition(() => flushSync(change));
  current = transition;
  transition.ready.catch(() => {});
  void transition.finished.finally(() => {
    if (current === transition) current = null;
  });
}

/** Whether the screen being drawn comes out of `morph`: it must not move by itself as well. */
export const isMorphing = () => current !== null;

/** Small and short: the answer to a click. */
export function pop(element: Element | null): void {
  if (!calm.matches) element?.animate({ scale: [1, 1.3, 1] }, { duration: 220, easing: 'ease-out' });
}
