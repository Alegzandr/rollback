// Which clips are picked, and what the mouse and the keyboard do with them.

import { useEffect } from 'react';
import type { Clip } from '../shared/types.ts';
import { askToDelete } from './remove.ts';
import { openClip } from './open.ts';
import { getState, setState, useStore } from './store.ts';

/** What the gallery shows, from the most recent to the oldest. Nothing else can be picked. */
let visible: Clip[] = [];
/** The same ones as the screen puts them, when that is not their order: a range takes what is between. */
let arranged: Clip[] | null = null;
/** Where a range starts: the last clip that was clicked. */
let anchor: number | null = null;

export function arrange(clips: Clip[] | null): void {
  arranged = clips;
}

/** The clips from one to the other, in either direction. */
function between(from: number | null, to: number): Clip[] {
  const clips = arranged ?? visible;
  const places = [from, to].map((id) => clips.findIndex((clip) => clip.id === id));
  return places.includes(-1) ? [] : clips.slice(Math.min(...places), Math.max(...places) + 1);
}

export const useIsPicked = (id: number) => useStore((s) => s.picked.has(id));

export function clearPicked(): void {
  anchor = null;
  if (getState().picked.size > 0) setState({ picked: new Set() });
}

export function pickAll(): void {
  setState({ picked: new Set(visible.map((clip) => clip.id)) });
}

/** `range`: up to this clip, from the last one picked. */
export function pick(clip: Clip, range = false): void {
  const picked = new Set(getState().picked);
  const chosen = range ? between(anchor, clip.id) : [];
  if (chosen.length > 0) {
    for (const other of chosen) picked.add(other.id);
  } else if (!picked.delete(clip.id)) {
    picked.add(clip.id);
  }
  anchor = picked.size > 0 ? clip.id : null;
  setState({ picked });
}

/** Exactly the clips between two of them, as the arrows do with Shift held. The range keeps its
 * start from one press to the next. */
export function pickBetween(from: number, to: number): void {
  if (anchor === null || getState().picked.size === 0) anchor = from;
  setState({ picked: new Set(between(anchor, to).map((clip) => clip.id)) });
}

/** A plain click on a line: the next Ctrl or Shift click starts from it, and takes it along. */
export function startFrom(clip: Clip): void {
  if (getState().picked.size === 0) anchor = clip.id;
}

type Keys = { ctrlKey: boolean; shiftKey: boolean };

/** Whether this click picks the clip. Once one is picked, a click no longer opens anything. */
export function picksWith(clip: Clip, keys: Keys): boolean {
  if (!keys.ctrlKey && !keys.shiftKey && getState().picked.size === 0) return false;
  const start = visible.find((other) => other.id === anchor);
  // The line that looked selected is part of the selection, as in Windows.
  if (getState().picked.size === 0 && start && start.id !== clip.id) {
    setState({ picked: new Set([start.id]) });
  }
  pick(clip, keys.shiftKey);
  return true;
}

/** `moment`: see `openClip`. */
export function clickClip(clip: Clip, keys: Keys, moment?: number): void {
  if (!picksWith(clip, keys)) openClip(clip, moment);
}

/** The clip that the Delete key is about when none is picked. */
export function pointed(): Clip | undefined {
  const { view, selected } = getState().ui;
  if (view === 'list') return visible.find((clip) => clip.id === selected) ?? visible[0];
  const element =
    document.activeElement?.closest<HTMLElement>('[data-clip]:focus-visible') ??
    document.querySelector<HTMLElement>(':is(.slice, .clip):hover [data-clip]');
  return visible.find((clip) => clip.id === Number(element?.dataset.clip));
}

/** The clips that an action on this one is about: all those picked when it is one of them. */
export const withPicked = (clip: Clip): Clip[] => {
  const { picked } = getState();
  return picked.has(clip.id) ? visible.filter((other) => picked.has(other.id)) : [clip];
};

export const shownClips = (): Clip[] => visible;

/** The keys of the gallery that act on clips. `clips`: what it shows. */
export function usePicking(clips: Clip[]): void {
  useEffect(() => {
    visible = clips;
    const { picked } = getState();
    const left = clips.filter((clip) => picked.has(clip.id));
    // What is no longer shown must not be deleted with the rest.
    if (left.length !== picked.size) setState({ picked: new Set(left.map((clip) => clip.id)) });
  }, [clips]);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.target instanceof HTMLSelectElement) return;
      const { picked } = getState();
      if (event.key === 'Delete' && !event.repeat) {
        const chosen = picked.size > 0 ? visible.filter((clip) => picked.has(clip.id)) : [pointed()];
        askToDelete(chosen.filter((clip) => clip !== undefined), visible);
      } else if (event.key === 'Escape') {
        clearPicked();
      } else if (event.key.toLowerCase() === 'a' && event.ctrlKey) {
        event.preventDefault();
        pickAll();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      visible = [];
      clearPicked();
    };
  }, []);
}
