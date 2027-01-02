import type { Status } from '../shared/types.ts';

/** Any shorter, a clip easily misses what mattered. */
export const SHORTEST = 120;
const LENGTHS = [SHORTEST, 180, 300, 480, 600, 900, 1200];

/** The clip lengths on offer: what fits in the buffer, and always the shortest one. */
export const lengthsFor = ({ busyRate, maxBytes }: Pick<Status, 'busyRate' | 'maxBytes'>) =>
  LENGTHS.filter((seconds, index) => index === 0 || seconds * busyRate <= maxBytes || maxBytes === 0);

/**
 * The length that clips really have: the engine drops what does not fit. The choice stays in the settings,
 * and comes back with the room for it.
 */
export const reachedLength = (seconds: number, status: Pick<Status, 'busyRate' | 'maxBytes'>) =>
  seconds * status.busyRate <= status.maxBytes || status.maxBytes === 0
    ? seconds
    : Math.min(seconds, lengthsFor(status).at(-1)!);

/** In bytes, for a clip or for the buffer that holds it. The engine never goes over `maxBytes`. */
export const weight = (seconds: number, rate: number, { maxBytes }: Pick<Status, 'maxBytes'>) =>
  Math.min(seconds * rate, maxBytes);
