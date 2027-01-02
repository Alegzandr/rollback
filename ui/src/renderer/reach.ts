// What this PC can record. What it cannot is never on offer.
import type { Settings, Status } from '../shared/types.ts';
import { SHORTEST } from './lengths.ts';

const HEIGHTS = [2160, 1440, 1080, 720];
/** What every site and player takes, up to the limit of the engine. */
const RATES = [120, 60, 30];

export type Room = Pick<Status, 'screenWidth' | 'screenHeight' | 'maxFps' | 'maxBytes'>;
type Picture = Pick<Settings, 'resolution' | 'fps'>;

/**
 * Bytes per second, before any measure: the same guess as in `engine/src/estimate.rs`. What was measured
 * since would make choices come and go with each game.
 */
export function cautiousRate(width: number, height: number, fps: number): number {
  return (width * height * 60 * (fps / 60) ** 0.75 * 0.4) / 8;
}

/** Same rounding as in the engine. */
export const widthFor = ({ screenWidth, screenHeight }: Room, height: number) =>
  Math.round((screenWidth * height) / screenHeight) & ~3;

/** Whether the shortest clip on offer fits. `null`: the height of the screen. */
function fits(room: Room, height: number | null, fps: number): boolean {
  // Nothing is known yet.
  if (room.maxBytes === 0) return true;
  const lines = height ?? room.screenHeight;
  return cautiousRate(widthFor(room, lines), lines, fps) * SHORTEST <= room.maxBytes;
}

export const ratesFor = (room: Room, height: number | null) =>
  RATES.filter((fps) => fps <= room.maxFps && fits(room, height, fps));

/** From the screen's own, `null`, to the lowest: those that fit at some frame rate. */
export const heightsFor = (room: Room): (number | null)[] =>
  [null, ...HEIGHTS.filter((height) => height < room.screenHeight)].filter((height) =>
    fits(room, height, Math.min(...RATES)),
  );

/** The closest picture that fits. Frames go first, as the sharpness is what was just chosen. */
export function within(room: Room, { resolution, fps }: Picture): Picture {
  if (fits(room, resolution, fps)) return { resolution, fps };
  const lines = (height: number | null) => height ?? Infinity;
  const height = heightsFor(room).find((height) => lines(height) <= lines(resolution));
  if (height === undefined) return { resolution, fps };
  return { resolution: height, fps: ratesFor(room, height).find((rate) => rate <= fps) ?? fps };
}
