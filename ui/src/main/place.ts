// Where the window was: it opens there again, as if it had only been put aside.

import { app, type Rectangle, screen } from 'electron';
import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { type Area, fit } from './fit.ts';

export const SMALLEST = { width: 1100, height: 640 };
const USUAL = { width: 1280, height: 820 };

interface Place extends Partial<Rectangle> {
  width: number;
  height: number;
  maximized: boolean;
}

const file = () => path.join(app.getPath('userData'), 'window.json');

export function rememberPlace(place: Place): void {
  try {
    writeFileSync(file(), JSON.stringify(place));
  } catch {
    // It opens in the middle of the screen next time.
  }
}

export function savedPlace(): Place {
  const screens = screen.getAllDisplays().map((display): Area => display.workArea);
  try {
    const saved = JSON.parse(readFileSync(file(), 'utf8'));
    const place = fit(saved, screens, SMALLEST);
    if (place) return { ...place, maximized: saved.maximized === true };
  } catch {
    // The first time.
  }
  return { ...USUAL, maximized: false };
}
