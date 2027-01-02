import type { Status } from '../shared/types.ts';

const LENGTHS = [120, 180, 300, 480, 600, 900, 1200];

/** The clip lengths on offer: what fits in memory, and always the shortest one. */
export const lengthsFor = ({ busyRate, maxBytes }: Pick<Status, 'busyRate' | 'maxBytes'>) =>
  LENGTHS.filter((seconds, index) => index === 0 || seconds * busyRate <= maxBytes || maxBytes === 0);

/** In bytes, for a clip or for the memory that holds it. The engine never goes over `maxBytes`. */
export const weight = (seconds: number, rate: number, { maxBytes }: Pick<Status, 'maxBytes'>) =>
  Math.min(seconds * rate, maxBytes);
