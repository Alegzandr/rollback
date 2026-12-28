// The timeline of the re-cut screen: the closer to the end, the more room a second gets. Same
// formula as in services/src/preview.rs, which cuts the pictures of the strip.

export class Curve {
  readonly #duration: number;
  readonly #bend: number;
  readonly #scale: number;

  constructor(duration: number, bend: number) {
    this.#duration = duration;
    this.#bend = bend;
    this.#scale = Math.log(1 + duration / bend);
  }

  /** From seconds to a position, from 0 to 1. */
  position(time: number): number {
    return 1 - Math.log(1 + (this.#duration - time) / this.#bend) / this.#scale;
  }

  time(position: number): number {
    const inside = Math.min(1, Math.max(0, position));
    return this.#duration - this.#bend * (Math.exp((1 - inside) * this.#scale) - 1);
  }
}

const MARKS = [1800, 1200, 600, 300, 180, 120, 60, 30, 15, 5];

export interface Tick {
  /** Seconds before the end. */
  before: number;
  position: number;
}

/** The whole length, then round times, then the end, `gap` apart from each other at least. */
export function ticksFor(duration: number, curve: Curve, gap: number): Tick[] {
  const ticks: Tick[] = [{ before: duration, position: 0 }];
  for (const before of MARKS) {
    if (before >= duration * 0.98) continue;
    const position = curve.position(duration - before);
    if (position - ticks.at(-1)!.position >= gap && 1 - position >= gap) ticks.push({ before, position });
  }
  return [...ticks, { before: 0, position: 1 }];
}
