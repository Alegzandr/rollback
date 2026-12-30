import type { Clip } from '../shared/types.ts';

export const WIDE = 16 / 9;

type Size = Pick<Clip, 'width' | 'height'>;

/** Shown stretched to 16:9. Same tolerance as in services/src/probe.rs. */
export const isNarrow = ({ width, height }: Size) => width / height < WIDE * 0.98;

/** What the user turned off is remembered for every clip of the same size. */
export const sizeOf = ({ width, height }: Size) => `${width}x${height}`;
