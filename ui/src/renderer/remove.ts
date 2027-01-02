// Deleting clips by hand. They leave the screen at once, and only go to the recycle bin once the
// offer to bring them back is over.

import type { Clip } from '../shared/types.ts';
import { type Act, did, forget } from './history.ts';
import { fade } from './motion.ts';
import { leaveClip } from './open.ts';
import { call, getState, go, Refused, reload, setState } from './store.ts';
import { t } from './text.ts';

/** Only a favorite asks first: its star was a promise. `around`: the clips shown with them, where
 * the next one is found. */
export function askToDelete(clips: Clip[], around: Clip[] = []): void {
  if (clips.length === 0) return;
  if (clips.some((clip) => clip.favorite)) setState({ asking: { clips, around } });
  else void remove(clips, around);
}

export function cancelDelete(): void {
  setState({ asking: null });
}

export function confirmDelete(): void {
  const { asking } = getState();
  setState({ asking: null });
  if (asking) void remove(asking.clips, asking.around);
}

async function remove(clips: Clip[], around: Clip[]): Promise<void> {
  const ids = clips.map((clip) => clip.id);
  const help = clips.every((clip) => clip.missing) ? t.deletedHelpMissing : t.deletedHelp;
  const act: Act = {
    done: { title: t.deleted(ids.length), text: help(ids.length) },
    undone: { title: t.undeleted, text: t.undeletedHelp(ids.length) },
    undo: async () => {
      await call('clips.restore', { ids });
      await reload(fade);
    },
    redo: () => take(ids, around),
    clips: ids,
    settle: () => void call('clips.settle', { ids }).catch(() => {}),
  };
  did(act);
  // Nothing more to offer for a moment that leaves.
  if (ids.includes(getState().news?.kept ?? -1)) setState({ news: null });
  try {
    await take(ids, around);
  } catch (error) {
    forget(act);
    const missing = error instanceof Refused && error.code === 'clipMissing';
    setState({ failure: { title: missing ? t.clipMissing : t.deleteFailed, text: '' } });
  }
}

/** They leave the screen, then the library. */
async function take(ids: number[], around: Clip[]): Promise<void> {
  const gone = new Set(ids);
  const hide = () => {
    const { snapshot, picked } = getState();
    if (!snapshot) return;
    setState({
      snapshot: { ...snapshot, clips: snapshot.clips.filter((clip) => !gone.has(clip.id)) },
      picked: new Set([...picked].filter((id) => !gone.has(id))),
    });
  };
  const { open } = getState().ui;
  if (open && gone.has(open.id)) {
    leaveClip(open.id, hide);
  } else {
    const focused = Number((document.activeElement as HTMLElement | null)?.dataset.clip);
    const next = nextTo(around, gone);
    fade(() => {
      hide();
      if (next && gone.has(getState().ui.selected ?? around[0]!.id)) go({ selected: next.id });
    });
    // The keyboard goes on from the next clip.
    if (next && gone.has(focused)) {
      requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-clip="${next.id}"]`)?.focus());
    }
  }
  try {
    await call('clips.delete', { ids });
  } finally {
    void reload();
  }
}

/** The clip after the last one that leaves, or the one before them all. */
function nextTo(around: Clip[], gone: Set<number>): Clip | undefined {
  const last = around.findLastIndex((clip) => gone.has(clip.id));
  return around[last + 1] ?? around.findLast((clip) => !gone.has(clip.id));
}
