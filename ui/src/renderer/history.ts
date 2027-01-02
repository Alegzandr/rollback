// What the user did and can take back. Ctrl + Z and Ctrl + Y go through it, one action at a time.

import { getState, setState } from './store.ts';
import { t } from './text.ts';

interface Said {
  title: string;
  text: string;
}

export interface Act {
  /** What the card says once it is done, and once it is undone. */
  done: Said;
  undone: Said;
  undo: () => Promise<unknown>;
  redo: () => Promise<unknown>;
  /** The clips it is about. */
  clips: number[];
  /** It can no longer be undone once the line has left. */
  settle?: () => void;
}

/** What the line offers: to undo the act, or to do it again. */
export interface Offer {
  act: Act;
  undone: boolean;
}

const MOST = 50;
let past: Act[] = [];
let future: Act[] = [];

/** `quiet`: the result shows by itself, and a click takes it back. */
export function did(act: Act, quiet = false): void {
  past = [...past, act].slice(-MOST);
  future = [];
  if (!quiet) offer(act, false);
}

/** The card is for this act. What it said before was seen: the user went on, and it does not come back. */
function offer(act: Act, undone: boolean): void {
  const { failure, offer: shown, news } = getState();
  const seen = !failure && !shown && news !== null && !news.pending;
  setState({ offer: { act, undone }, failure: null, ...(seen && { news: null }) });
}

/** It did not happen after all. */
export function forget(act: Act): void {
  past = past.filter((other) => other !== act);
  future = future.filter((other) => other !== act);
  if (getState().offer?.act === act) setState({ offer: null });
}

export async function undo(act: Act): Promise<void> {
  past = past.filter((other) => other !== act);
  future = [...future, act];
  await move(act, true);
}

export async function redo(act: Act): Promise<void> {
  future = future.filter((other) => other !== act);
  past = [...past, act];
  await move(act, false);
}

/** Ctrl + Z and Ctrl + Y. In the re-cut screen, never for another clip that nothing there shows. */
export function byKey(again: boolean): void {
  const act = (again ? future : past).at(-1);
  const { offer: shown, ui } = getState();
  if (!act || (ui.open && shown?.act !== act && !act.clips.includes(ui.open.id))) return;
  void (again ? redo : undo)(act);
}

async function move(act: Act, undone: boolean): Promise<void> {
  // Always said: what changes may be out of sight.
  offer(act, undone);
  try {
    await (undone ? act.undo() : act.redo());
  } catch {
    forget(act);
    setState({ failure: undone ? { title: t.undoFailed, text: t.undoFailedHelp } : { title: t.redoFailed, text: '' } });
  }
}

/** The line has left. */
export function settle(): void {
  setState({ offer: null });
  const over = past.filter((act) => act.settle);
  past = past.filter((act) => !act.settle);
  for (const act of over) act.settle!();
}
