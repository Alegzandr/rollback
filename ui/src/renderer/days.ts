// Clips by day. A day runs from 6 AM to 6 AM, so that an evening is not split.

import type { Clip } from '../shared/types.ts';

const START_HOUR = 6;
const HOUR = 3_600_000;

export interface Day {
  /** Midnight of the calendar day, which names it. */
  time: number;
  /** From the most recent to the oldest. */
  clips: Clip[];
}

const midnight = (time: number) => new Date(time).setHours(0, 0, 0, 0);

export const dayOf = (time: number) => midnight(time - START_HOUR * HOUR);

/** Hours since 6 AM, from 0 to 24, as the clock shows them. */
export function hourOf(time: number): number {
  const date = new Date(time);
  return ((date.getHours() + 24 - START_HOUR) % 24) + date.getMinutes() / 60;
}

/** `clips` go from the most recent to the oldest. */
export function byDay(clips: Clip[]): Day[] {
  const days: Day[] = [];
  for (const clip of clips) {
    const time = dayOf(clip.takenAt);
    const last = days.at(-1);
    if (last?.time === time) last.clips.push(clip);
    else days.push({ time, clips: [clip] });
  }
  return days;
}

export interface Scale {
  /** Hours since 6 AM. */
  start: number;
  length: number;
}

/** The hours that hold every clip, at least 4 of them: a single game must not look stretched. */
export function scaleOf(clips: Clip[]): Scale {
  const hours = clips.map((clip) => hourOf(clip.takenAt));
  const start = Math.floor(Math.min(...hours));
  const end = Math.ceil(Math.max(...hours));
  const length = Math.max(4, end - start);
  return { start: Math.max(0, Math.min(start, 24 - length)), length };
}

/** One label per hour, or fewer when there is no room. */
export function ticksOf(scale: Scale, width: number): number[] {
  const step = [1, 2, 3, 4, 6].find((hours) => (width / scale.length) * hours >= 64) ?? 6;
  const ticks = [];
  for (let hour = scale.start; hour <= scale.start + scale.length; hour += step) ticks.push(hour);
  return ticks;
}

/** A time of any day, to write the label of a tick. */
export const tickTime = (hour: number) => new Date(2026, 0, 1, START_HOUR + hour).getTime();

/** "Today", "Yesterday", or `null` for the other days. */
export function nearDay(day: number, now = Date.now()): 'today' | 'yesterday' | null {
  const today = dayOf(now);
  if (day === today) return 'today';
  return day === midnight(today - 12 * HOUR) ? 'yesterday' : null;
}
