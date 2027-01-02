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

/** The hours shown, from the first to the last. The more clips an hour has, the more room it
 * gets: an evening of games is not squeezed next to an empty afternoon. */
export interface Scale {
  /** Hours since 6 AM. */
  start: number;
  /** Where each hour begins, from 0 to 1. The last one is the end. */
  edges: number[];
}

/** At least 4 hours: a single game must not look stretched. */
export function scaleOf(days: Day[]): Scale {
  const busiest = new Array<number>(24).fill(0);
  for (const day of days) {
    const counts = new Array<number>(24).fill(0);
    for (const clip of day.clips) counts[Math.floor(hourOf(clip.takenAt))]!++;
    counts.forEach((count, hour) => (busiest[hour] = Math.max(busiest[hour]!, count)));
  }
  const first = busiest.findIndex((count) => count > 0);
  const last = busiest.findLastIndex((count) => count > 0) + 1;
  const length = Math.max(4, last - first);
  const start = Math.max(0, Math.min(first, 24 - length));
  const weights = busiest.slice(start, start + length).map((count) => 1 + 2 * Math.min(count, 4));
  const total = weights.reduce((sum, weight) => sum + weight, 0);
  let sum = 0;
  return { start, edges: [0, ...weights.map((weight) => (sum += weight) / total)] };
}

/** From an hour to a position, from 0 to 1. */
export function positionOf(scale: Scale, hour: number): number {
  const inside = Math.min(scale.edges.length - 2, Math.max(0, Math.floor(hour) - scale.start));
  const [from, to] = [scale.edges[inside]!, scale.edges[inside + 1]!];
  return from + (to - from) * (hour - scale.start - inside);
}

/** The hours that have enough room for their label. */
export function ticksOf(scale: Scale, width: number): number[] {
  let last = -Infinity;
  return scale.edges.flatMap((edge, index) => {
    if (edge * width - last < 44) return [];
    last = edge * width;
    return [scale.start + index];
  });
}

export interface Place {
  left: number;
  width: number;
}

/** Puts pictures side by side, each as close as possible to its hour. When they do not all fit,
 * they get narrower. `wanted` goes from left to right. */
export function placesOf(wanted: number[], room: number, card: number, gap: number): Place[] {
  const width = Math.min(card, Math.floor((room + gap) / wanted.length) - gap);
  const places: Place[] = [];
  let next = 0;
  for (const left of wanted) {
    places.push({ left: Math.max(next, left), width });
    next = places.at(-1)!.left + width + gap;
  }
  let end = room;
  for (const place of places.toReversed()) {
    place.left = Math.round(Math.min(place.left, end - width));
    end = place.left - gap;
  }
  return places;
}

/** A time of any day, to write the label of a tick. */
export const tickTime = (hour: number) => new Date(2026, 0, 1, START_HOUR + hour).getTime();

/** "Today", "Yesterday", or `null` for the other days. */
export function nearDay(day: number, now = Date.now()): 'today' | 'yesterday' | null {
  const today = dayOf(now);
  if (day === today) return 'today';
  return day === midnight(today - 12 * HOUR) ? 'yesterday' : null;
}
