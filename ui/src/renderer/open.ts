import type { Clip } from '../shared/types.ts';
import { go } from './store.ts';

/** What Rollback suggests to keep, before the shortcut. */
export const SUGGESTED_SECONDS = 30;

/** `moment`: seconds, when the user found one in the gallery. */
export function openClip(clip: Clip, moment?: number): void {
  if (clip.missing) return;
  if (clip.moment) {
    const [start, end] = clip.moment;
    go({ open: { id: clip.id, start, end, position: moment ?? start }, selected: clip.id, destination: 'moment' });
    return;
  }
  const suggestion = Math.max(0, clip.duration - SUGGESTED_SECONDS);
  const position = moment ?? suggestion;
  // A moment inside the suggestion only moves the playhead.
  const start = Math.min(position, suggestion);
  const end = start + Math.min(clip.duration, SUGGESTED_SECONDS);
  go({ open: { id: clip.id, start, end, position }, selected: clip.id, destination: 'moment' });
}
