import type { Clip } from '../shared/types.ts';
import { go } from './store.ts';

/** What Rollback suggests to keep, before the shortcut. */
export const SUGGESTED_SECONDS = 30;

/** `moment`: seconds, when the user found one in the gallery. */
export function openClip(clip: Clip, moment?: number): void {
  if (clip.missing) return;
  const suggestion = Math.max(0, clip.duration - SUGGESTED_SECONDS);
  const position = moment ?? suggestion;
  // A moment inside the suggestion only moves the playhead.
  const start = Math.min(position, suggestion);
  go({ open: { id: clip.id, start, end: start + Math.min(clip.duration, SUGGESTED_SECONDS), position }, selected: clip.id });
}
