import type { Clip } from '../shared/types.ts';
import { go } from './store.ts';

/** What Rollback suggests to keep, before the shortcut. */
export const SUGGESTED_SECONDS = 30;

export function openClip(clip: Clip): void {
  if (clip.missing) return;
  const start = Math.max(0, clip.duration - SUGGESTED_SECONDS);
  go({ open: { id: clip.id, start, end: clip.duration, position: start }, selected: clip.id });
}
