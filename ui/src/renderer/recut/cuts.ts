/** Seconds that a moment lasts at least. */
export const SHORTEST = 0.5;

/** A copy without a new encoding begins at a key frame: nothing else is offered, so that the first
 * picture shown is the first one of the file. There is one per second. */
export function cutNear(cuts: number[], time: number, limit: number): number {
  let best = 0;
  for (const cut of cuts) if (cut <= limit && Math.abs(cut - time) < Math.abs(best - time)) best = cut;
  return best;
}

/** Where the last `seconds` begin. */
export const lastOf = (cuts: number[], length: number, seconds: number) => cutNear(cuts, length - seconds, length - SHORTEST);
