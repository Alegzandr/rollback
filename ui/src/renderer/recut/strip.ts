// Draws the timeline of the re-cut screen, only when something changes. The pictures and the
// waves are drawn once on the side: moving a handle only copies them.

import type { Curve } from './curve.ts';

export const PICTURES = 64;
const WAVE = 32;
const EDGE = 4;
/** The playhead goes over the top of the strip. */
const OVER = 8;
export const HEIGHT = OVER + EDGE + PICTURES + 2 * WAVE + EDGE;
export const HANDLE = 12;

export interface Sounds {
  /** One byte per step, for each track. */
  tracks: Uint8Array[];
  perSecond: number;
  /** From 0 to 1. */
  volumes: number[];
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
  #selection: Selection;
  #pictures: HTMLImageElement | null = null;
  #pictureCount = 1;
  #sounds: Sounds | null = null;
  #colors: Record<'canvas' | 'surface' | 'text' | 'muted' | 'accent' | 'onAccent', string>;
  #frame = 0;
  #stale = true;

  constructor(canvas: HTMLCanvasElement, curve: Curve, selection: Selection) {
    this.#canvas = canvas;
    this.#curve = curve;
    this.#selection = selection;
    this.#colors = colors();
  }

  setPictures(pictures: HTMLImageElement, count: number): void {
    this.#pictures = pictures;
    this.#pictureCount = count;
    this.redraw();
  }

  setSounds(sounds: Sounds): void {
    this.#sounds = sounds;
    this.redraw();
  }

  select(selection: Selection): void {
    this.#selection = selection;
    this.#ask();
  }

  /** The size, the theme or the content changed. */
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
    pen.drawImage(this.#back, 0, 0);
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
    pen.fillStyle = onAccent;
    for (const handle of [start, end - HANDLE]) pen.fillRect(handle + 5, top + height / 2 - 12, 2, 24);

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
    pen.roundRect(0, OVER + EDGE, width, PICTURES + 2 * WAVE, 6);
    pen.clip();
    pen.fillStyle = this.#colors.canvas;
    pen.fillRect(0, 0, width, HEIGHT);
    if (this.#pictures) this.#drawPictures(pen, this.#pictures, width);
    if (this.#sounds) this.#drawWaves(pen, this.#sounds, width, ratio);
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

  #drawWaves(pen: CanvasRenderingContext2D, sounds: Sounds, width: number, ratio: number): void {
    const step = 1 / ratio;
    sounds.tracks.forEach((track, index) => {
      const middle = OVER + EDGE + PICTURES + WAVE * (index + 0.5);
      const volume = sounds.volumes[index] ?? 1;
      pen.fillStyle = index === 0 ? this.#colors.text : this.#colors.muted;
      pen.globalAlpha = volume === 0 ? 0.15 : 0.25 + volume * 0.75;
      for (let x = 0; x < width; x += step) {
        // Several steps share a pixel far from the end: the loudest one shows.
        const from = Math.floor(this.#curve.time(x / width) * sounds.perSecond);
        const to = Math.max(from + 1, Math.floor(this.#curve.time((x + step) / width) * sounds.perSecond));
        let level = 0;
        for (let i = from; i < to; i++) level = Math.max(level, track[i] ?? 0);
        const half = Math.max(0.5, (level / 255) * (WAVE / 2 - 2));
        pen.fillRect(x, middle - half, step, 2 * half);
      }
    });
    pen.globalAlpha = 1;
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
