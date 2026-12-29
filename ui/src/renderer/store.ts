// What the engine says, and where the user is. One object replaced at each change: components
// pick what they need from it.

import { useSyncExternalStore } from 'react';
import type { Calls, Events, Export, Memory, Snapshot } from '../shared/types.ts';

const bridge = window.rollback;

export interface Toast {
  kind: 'success' | 'failure';
  title: string;
  text: string;
}

export interface State {
  /** `null` until the engine has answered. */
  snapshot: Snapshot | null;
  connected: boolean;
  /** The engine did not answer for a while. */
  lost: boolean;
  ui: Memory;
  toast: Toast | null;
}

const FIRST_TIME: Memory = {
  screen: 'gallery',
  view: 'timeline',
  favorites: false,
  game: null,
  selected: null,
  scroll: 0,
  open: null,
  destination: 'original',
  pcVolume: 1,
  micVolume: 1,
  unstretched: [],
  frames: {},
};

let state: State = { snapshot: null, connected: false, lost: false, ui: FIRST_TIME, toast: null };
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

let loading = false;
let again = false;

/** Changes that come in a row only ask once more at the end. */
export async function reload(): Promise<void> {
  if (loading) {
    again = true;
    return;
  }
  loading = true;
  try {
    const snapshot = await call('snapshot');
    const first = state.snapshot === null;
    // Every game again: the clip that was just saved must not be hidden.
    const ui = first ? { ...FIRST_TIME, ...snapshot.memory, game: null } : state.ui;
    const wasThere = !ui.open || snapshot.clips.some((clip) => clip.id === ui.open?.id && !clip.missing);
    setState({ snapshot, ui: wasThere ? ui : { ...ui, open: null }, connected: true, lost: false });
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
on('exports', (exports) => {
  if (state.snapshot) setState({ snapshot: { ...state.snapshot, exports } });
});

/** Tells once about each export that ends while the window is there. */
export function watchExports(onEnd: (item: Export) => void): () => void {
  const running = new Set<number>();
  for (const item of state.snapshot?.exports ?? []) if (isActive(item)) running.add(item.id);
  return on('exports', (exports) => {
    for (const item of exports) {
      if (isActive(item)) running.add(item.id);
      else if (running.delete(item.id)) onEnd(item);
    }
  });
}

export const isActive = (item: Export) => item.state === 'waiting' || item.state === 'running';

window.addEventListener('focus', () => {
  if (state.connected) void call('refresh').catch(() => {});
});
void reload();
