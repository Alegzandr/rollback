// Draws the timeline of the re-cut screen, only when something changes. The pictures and the
// waves are drawn once on the side: moving a handle only copies them.

import type { Curve } from './curve.ts';

export const PICTURES = 72;
/** The game, then the microphone. */
const WAVES = [44, 28];
const WAVES_HEIGHT = 72;
/** A bar of sound, and the gap after it. */
const BAR = 2;
const BAR_STEP = 3;
const EDGE = 4;
/** The playhead goes over the top of the strip. */
const OVER = 8;
export const HEIGHT = OVER + EDGE + PICTURES + WAVES_HEIGHT + EDGE;
export const HANDLE = 14;
/** The marks where a clip can begin. */
const CUT = 8;
const CUT_GAP = 6;
const FADE_MS = 150;

export interface Sounds {
  /** One byte per step, for each track. */
  tracks: Uint8Array[];
  perSecond: number;
}

export interface Selection {
  start: number;
  end: number;
  position: number;
}

export class Strip {
  readonly #canvas: HTMLCanvasElement;
  readonly #back = document.createElement('canvas');
  readonly #curve: Curve;
  readonly #cuts: number[];
  #selection: Selection;
  #pictures: HTMLImageElement | null = null;
  #pictureCount = 1;
  #sounds: Sounds | null = null;
  #colors: Record<'canvas' | 'surface' | 'text' | 'muted' | 'accent' | 'onAccent', string>;
  #frame = 0;
  #filledAt = -FADE_MS;
  #stale = true;

  constructor(canvas: HTMLCanvasElement, curve: Curve, cuts: number[], selection: Selection) {
    this.#canvas = canvas;
    this.#curve = curve;
    this.#cuts = cuts;
    this.#selection = selection;
    this.#colors = colors();
  }

  /** The pictures and the sounds, which come in softly. */
  fill(pictures: HTMLImageElement | null, count: number, sounds: Sounds | null): void {
    this.#pictures = pictures;
    this.#pictureCount = count;
    this.#sounds = sounds;
    this.#filledAt = performance.now();
    this.redraw();
  }

  select(selection: Selection): void {
    this.#selection = selection;
    this.#ask();
  }

  /** The size or the content changed. */
  redraw(): void {
    this.#colors = colors();
    this.#stale = true;
    this.#ask();
  }

  close(): void {
    cancelAnimationFrame(this.#frame);
    this.#back.width = this.#back.height = 0;
  }

  /** At most once per refresh of the screen. */
  #ask(): void {
    if (this.#frame === 0) this.#frame = requestAnimationFrame(() => this.#draw());
  }

  #draw(): void {
    this.#frame = 0;
    const [width, ratio] = [this.#canvas.clientWidth, window.devicePixelRatio];
    if (width === 0) return;
    if (this.#stale) {
      for (const canvas of [this.#canvas, this.#back]) {
        canvas.width = Math.round(width * ratio);
        canvas.height = Math.round(HEIGHT * ratio);
      }
      this.#drawBack(width, ratio);
      this.#stale = false;
    }
    const pen = this.#canvas.getContext('2d')!;
    pen.setTransform(1, 0, 0, 1, 0, 0);
    pen.clearRect(0, 0, this.#canvas.width, this.#canvas.height);
    const filled = Math.min(1, (performance.now() - this.#filledAt) / FADE_MS);
    pen.globalAlpha = filled;
    pen.drawImage(this.#back, 0, 0);
    pen.globalAlpha = 1;
    if (filled < 1) this.#ask();
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);

    const x = (time: number) => this.#curve.position(time) * width;
    const [start, end, position] = [x(this.#selection.start), x(this.#selection.end), x(this.#selection.position)];
    const top = OVER;
    const height = HEIGHT - OVER;
    const { surface, accent, onAccent, text } = this.#colors;

    pen.globalAlpha = 0.76;
    pen.fillStyle = surface;
    pen.fillRect(0, top, start, height);
    pen.fillRect(end, top, width - end, height);
    pen.globalAlpha = 1;

    pen.fillStyle = accent;
    pen.fillRect(start, top, end - start, EDGE);
    pen.fillRect(start, HEIGHT - EDGE, end - start, EDGE);
    pen.beginPath();
    pen.roundRect(start, top, HANDLE, height, 4);
    pen.roundRect(end - HANDLE, top, HANDLE, height, 4);
    pen.fill();
    pen.strokeStyle = onAccent;
    pen.lineWidth = 2;
    pen.beginPath();
    for (const [handle, way] of [[start, 1], [end - HANDLE, -1]] as const) {
      const [middle, y] = [handle + HANDLE / 2, top + height / 2];
      pen.moveTo(middle + 2 * way, y - 6);
      pen.lineTo(middle - 2 * way, y);
      pen.lineTo(middle + 2 * way, y + 6);
    }
    pen.stroke();

    // Kept inside the canvas at both ends.
    const head = Math.min(width - 2, Math.max(1, position));
    pen.fillStyle = surface;
    pen.fillRect(head - 2, 0, 4, HEIGHT);
    pen.fillStyle = text;
    pen.fillRect(head - 1, 0, 2, HEIGHT);
  }

  #drawBack(width: number, ratio: number): void {
    const pen = this.#back.getContext('2d')!;
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    pen.beginPath();
    pen.roundRect(0, OVER + EDGE, width, PICTURES + WAVES_HEIGHT, 6);
    pen.clip();
    pen.fillStyle = this.#colors.canvas;
    pen.fillRect(0, 0, width, HEIGHT);
    if (this.#pictures) this.#drawPictures(pen, this.#pictures, width);
    this.#drawCuts(pen, width);
    if (this.#sounds) this.#drawWaves(pen, this.#sounds, width);
  }

  /** Where a clip can begin, as long as there is room to tell one from the next. */
  #drawCuts(pen: CanvasRenderingContext2D, width: number): void {
    let last = width;
    pen.fillStyle = '#fff';
    for (const cut of this.#cuts.toReversed()) {
      const x = Math.round(this.#curve.position(cut) * width);
      if (cut > 0 && last - x < CUT_GAP && last !== width) break;
      pen.fillRect(x, OVER + EDGE + PICTURES - CUT, 1, CUT);
      last = x;
    }
  }

  /** Each picture fills its part of the strip, cut on the sides or on top as needed. */
  #drawPictures(pen: CanvasRenderingContext2D, pictures: HTMLImageElement, width: number): void {
    const count = this.#pictureCount;
    const [own, slot] = [pictures.naturalWidth / count, width / count];
    const scale = Math.max(slot / own, PICTURES / pictures.naturalHeight);
    const [cutWidth, cutHeight] = [slot / scale, PICTURES / scale];
    pen.imageSmoothingQuality = 'high';
    for (let i = 0; i < count; i++) {
      const left = i * own + (own - cutWidth) / 2;
      const top = (pictures.naturalHeight - cutHeight) / 2;
      pen.drawImage(pictures, left, top, cutWidth, cutHeight, i * slot, OVER + EDGE, slot + 0.5, PICTURES);
    }
  }

  #drawWaves(pen: CanvasRenderingContext2D, sounds: Sounds, width: number): void {
    let top = OVER + EDGE + PICTURES;
    sounds.tracks.forEach((track, index) => {
      const height = WAVES[index]!;
      const middle = top + height / 2;
      top += height;
      pen.fillStyle = index === 0 ? this.#colors.text : this.#colors.muted;
      for (let x = 0; x < width; x += BAR_STEP) {
        // Several steps share a bar far from the end: the loudest one shows.
        const from = Math.floor(this.#curve.time(x / width) * sounds.perSecond);
        const to = Math.max(from + 1, Math.floor(this.#curve.time((x + BAR_STEP) / width) * sounds.perSecond));
        let level = 0;
        for (let i = from; i < to; i++) level = Math.max(level, track[i] ?? 0);
        // Closer to what the ear hears: a voice stays visible next to a gunshot.
        const half = Math.max(0.5, Math.sqrt(level / 255) * (height / 2 - 4));
        pen.fillRect(x, middle - half, BAR, 2 * half);
      }
    });
  }
}

function colors() {
  const style = getComputedStyle(document.documentElement);
  const read = (name: string) => style.getPropertyValue(name).trim();
  return {
    canvas: read('--canvas'),
    surface: read('--surface'),
    text: read('--text'),
    muted: read('--text-muted'),
    accent: read('--accent'),
    onAccent: read('--on-accent'),
  };
}
