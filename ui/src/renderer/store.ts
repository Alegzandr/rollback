// What the engine says, and where the user is. One object replaced at each change: components
// pick what they need from it.

import { useSyncExternalStore } from 'react';
import type { Calls, Clip, Events, Memory, SettingChange, Settings, Snapshot } from '../shared/types.ts';
import type { Offer } from './history.ts';
import { preload } from './Picture.tsx';

const bridge = window.rollback;

/** What does not show by itself. */
export interface News {
  title: string;
  text: string;
  /** Replaced by its outcome. */
  pending?: boolean;
  /** The clip that was just adjusted. */
  kept?: number;
  /** Opens the folder where the result is. */
  folder?: () => void;
}

export interface Failure {
  title: string;
  text: string;
  /** When it may work the next time. */
  retry?: () => void;
}

export interface State {
  /** `null` until the engine has answered. */
  snapshot: Snapshot | null;
  connected: boolean;
  /** The engine did not answer for a while. */
  lost: boolean;
  ui: Memory;
  /** The line at the bottom shows the first of these three. */
  failure: Failure | null;
  offer: Offer | null;
  news: News | null;
  /** Clips picked in the gallery. */
  picked: ReadonlySet<number>;
  /** Deleting these waits for a yes. */
  asking: { clips: Clip[]; around: Clip[] } | null;
}

const FIRST_TIME: Memory = {
  screen: 'gallery',
  view: 'timeline',
  favorites: false,
  game: null,
  selected: null,
  scroll: 0,
  open: null,
  latest: null,
  unstretched: [],
};

let state: State = {
  snapshot: null,
  connected: false,
  lost: false,
  ui: FIRST_TIME,
  failure: null,
  offer: null,
  news: null,
  picked: new Set(),
  asking: null,
};
const listeners = new Set<() => void>();

export const getState = () => state;

export function setState(change: Partial<State>): void {
  state = { ...state, ...change };
  for (const listener of listeners) listener();
}

export function useStore<T>(pick: (state: State) => T): T {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => pick(state),
  );
}

/** Changes where the user is. Kept by the engine, for the next time the window opens. */
export function go(change: Partial<Memory>): void {
  setState({ ui: { ...state.ui, ...change } });
  bridge.remember(state.ui);
}

export class Refused extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

export async function call<M extends keyof Calls>(
  method: M,
  ...params: Calls[M][0] extends undefined ? [] : [Calls[M][0]]
): Promise<Calls[M][1]> {
  const answer = await bridge.call(method, params[0]);
  if ('error' in answer) throw new Refused(answer.error.code, answer.error.message);
  return answer.result as Calls[M][1];
}

const handlers = new Map<string, Set<(data: never) => void>>();

export function on<E extends keyof Events>(event: E, handler: (data: Events[E]) => void): () => void {
  const set = handlers.get(event) ?? new Set();
  handlers.set(event, set.add(handler));
  return () => set.delete(handler);
}

bridge.on((event, data) => {
  for (const handler of handlers.get(event) ?? []) handler(data as never);
});

/** What the user just changed shows at once. The engine, which answers in order, confirms it or
 * puts back what was there. */
async function atOnce(change: (snapshot: Snapshot) => Snapshot, ask: () => Promise<unknown>): Promise<void> {
  if (state.snapshot) setState({ snapshot: change(state.snapshot) });
  try {
    await ask();
  } finally {
    void reload();
  }
}

export function setFavorite(ids: number[], favorite: boolean): void {
  const change = (clip: Clip) => (ids.includes(clip.id) ? { ...clip, favorite } : clip);
  atOnce(
    (snapshot) => ({ ...snapshot, clips: snapshot.clips.map(change) }),
    () => Promise.all(ids.map((id) => call('clip.favorite', { id, favorite }))),
  ).catch(() => {});
}

/** Fails when the engine refuses. */
export function setSetting(change: SettingChange): Promise<void> {
  // The size in use comes with the answer: the slider shows its own value until then.
  const slow = change.key === 'maxSpace';
  const settings = slow ? {} : ({ [change.key]: change.value } as Partial<Settings>);
  return atOnce(
    (snapshot) => ({ ...snapshot, settings: { ...snapshot.settings, ...settings } }),
    () => call('settings.set', change),
  );
}

/** Past this, the clip comes in first. */
const PICTURE_MS = 150;
let loading = false;
let again = false;

/** Changes that come in a row only ask once more at the end. `show`: how the new state comes in. */
export async function reload(show = (change: () => void) => change()): Promise<void> {
  if (loading) {
    again = true;
    return;
  }
  loading = true;
  try {
    const snapshot = await call('snapshot');
    // The connection may be older than the page, which then never heard of it.
    window.clearTimeout(lostTimer);
    const first = state.snapshot === null;
    const latest = snapshot.clips[0];
    if (!first && latest?.thumbnail && latest.preview !== state.snapshot?.clips[0]?.preview) {
      // A clip that was just saved comes in with its picture.
      const picture = preload(`/preview/${latest.preview}/poster.jpg`).decode().catch(() => {});
      await Promise.race([picture, new Promise((resolve) => setTimeout(resolve, PICTURE_MS))]);
    }
    // Every game again: the clip that was just saved must not be hidden.
    let ui = first ? { ...FIRST_TIME, ...snapshot.memory, game: null } : state.ui;
    const isNew = latest !== undefined && latest.takenAt > (ui.latest ?? 0);
    // Saved while the window was closed: the gallery opens on it, wherever the user was.
    if (first && isNew && ui.latest !== null) ui = { ...ui, screen: 'gallery', favorites: false, scroll: 0, selected: null };
    if (isNew) ui = { ...ui, latest: latest.takenAt };
    const wasThere = !ui.open || snapshot.clips.some((clip) => clip.id === ui.open?.id && !clip.missing);
    show(() => setState({ snapshot, ui: wasThere ? ui : { ...ui, open: null }, connected: true, lost: false }));
    if (isNew) bridge.remember(state.ui);
  } catch {
    // Disconnected: the connection asks again when it comes back.
  } finally {
    loading = false;
    if (again) {
      again = false;
      void reload();
    }
  }
}

const LOST_MS = 4000;
let lostTimer = window.setTimeout(() => setState({ lost: true }), LOST_MS);

on('connected', (connected) => {
  window.clearTimeout(lostTimer);
  setState({ connected });
  if (connected) void reload();
  else lostTimer = window.setTimeout(() => setState({ lost: true }), LOST_MS);
});
on('changed', () => void reload());
on('status', (status) => {
  // Once per second: only the settings and a warning show it.
  if (state.snapshot) setState({ snapshot: { ...state.snapshot, status } });
});
on('export', (now) => {
  if (!state.snapshot) return;
  setState({ snapshot: { ...state.snapshot, export: now } });
});
window.addEventListener('focus', () => {
  if (state.connected) void call('refresh').catch(() => {});
});
void reload();
