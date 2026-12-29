import type { Clip } from '../shared/types.ts';
import { go } from './store.ts';

/** What Rollback suggests to keep, before the shortcut. */
export const SUGGESTED_SECONDS = 30;

/** `moment`: seconds, when the user found one in the gallery. */
export function openClip(clip: Clip, moment?: number): void {
  if (clip.missing) return;
  // A clip that was already adjusted is as long as it should be.
  const length = clip.adjusted ? clip.duration : Math.min(clip.duration, SUGGESTED_SECONDS);
  const suggestion = clip.duration - length;
  const position = moment ?? suggestion;
  // A moment inside the suggestion only moves the playhead.
  const start = Math.min(position, suggestion);
  const end = start + length;
  go({ open: { id: clip.id, start, end, position }, selected: clip.id, destination: 'moment' });
}
