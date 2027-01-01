import type { Clip, ClipDetails } from '../shared/types.ts';
import { morph } from './motion.ts';
import { preload } from './Picture.tsx';
import { call, go } from './store.ts';

/** What Rollback suggests to keep, before the shortcut. */
export const SUGGESTED_SECONDS = 30;
/** Nobody feels a wait this short. Past it, the re-cut screen fills itself once it is open. */
const WAIT_MS = 80;

interface Opening {
  id: number;
  answer: Promise<ClipDetails>;
  details: ClipDetails | null;
  /** The user found the moment in the strip of pictures: the screen starts from there. */
  browsed: boolean;
}

let opening: Opening | null = null;

/** Asks as soon as the user clicks, before the screen changes. */
function ask(id: number, browsed: boolean): Opening {
  const asked: Opening = { id, answer: call('clip.open', { id }), details: null, browsed };
  asked.answer.then(
    (details) => (asked.details = details),
    () => {},
  );
  opening = asked;
  return asked;
}

/** What is known of the clip being opened. Asks for it when the window comes back on a clip. */
export const openingOf = (id: number): Opening => (opening?.id === id ? opening : ask(id, false));

export function closed(id: number): void {
  if (opening?.id !== id) return;
  opening = null;
  void call('clip.close').catch(() => {});
}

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
  const { answer } = ask(clip.id, moment !== undefined);
  if (clip.thumbnail) {
    preload(`/preview/${clip.preview}/strip.jpg`);
    if (moment === undefined) preload(`/preview/${clip.preview}/poster.jpg`);
  }
  const enough = Promise.race([answer.catch(() => {}), new Promise((resolve) => setTimeout(resolve, WAIT_MS))]);
  morph('open', clip.id, () => go({ open: { id: clip.id, start, end, position }, selected: clip.id }), enough);
}

/** `also`: what changes in the gallery at the same time. */
export const leaveClip = (id: number, also = () => {}) =>
  morph('close', id, () => {
    go({ open: null });
    also();
  });
