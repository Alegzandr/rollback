// The 9:16 frame of a vertical clip, in fractions of the picture as it is shown.

import type { Frame } from '../../shared/types.ts';

export const VERTICAL = 9 / 16;
const MIN_WIDTH = 0.16;

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/** Up to full height, the frame keeps its shape. Wider, it shows more of the game, and the
 * picture will be smaller than the screen of the phone. `shape`: width over height. */
export function makeFrame(width: number, centerX: number, centerY: number, shape: number): Frame {
  const kept = clamp(width, MIN_WIDTH, 1);
  const height = Math.min(1, (kept * shape) / VERTICAL);
  return {
    x: clamp(centerX - kept / 2, 0, 1 - kept),
    y: clamp(centerY - height / 2, 0, 1 - height),
    width: kept,
    height,
  };
}

export const defaultFrame = (shape: number) => makeFrame(VERTICAL / shape, 0.5, 0.5, shape);

export function moveFrame(frame: Frame, dx: number, dy: number, shape: number): Frame {
  return makeFrame(frame.width, frame.x + frame.width / 2 + dx, frame.y + frame.height / 2 + dy, shape);
}

/** Pulls an edge: the other one stays in place. */
export function pullFrame(frame: Frame, edge: 'left' | 'right', dx: number, shape: number): Frame {
  const right = frame.x + frame.width;
  const middle = frame.y + frame.height / 2;
  if (edge === 'left') {
    const width = clamp(frame.width - dx, MIN_WIDTH, right);
    return makeFrame(width, right - width / 2, middle, shape);
  }
  const width = clamp(frame.width + dx, MIN_WIDTH, 1 - frame.x);
  return makeFrame(width, frame.x + width / 2, middle, shape);
}

/** Draws the vertical clip from the picture already decoded for the main view. */
export function drawPreview(canvas: HTMLCanvasElement, small: HTMLCanvasElement, video: HTMLVideoElement, frame: Frame, shape: number): void {
  const { videoWidth, videoHeight } = video;
  if (videoWidth === 0 || canvas.width === 0) return;
  const pen = canvas.getContext('2d', { alpha: false })!;
  const [width, height] = [canvas.width, canvas.height];
  const kept = (frame.width * shape) / frame.height;
  const inner = Math.min(height, width / kept);
  if (inner < height - 1) {
    // Reduced to a few pixels, then enlarged: a blur that costs nothing.
    const [w, h] = [(small.width = 18), (small.height = 32)];
    const cut = (VERTICAL / shape) * videoWidth;
    small.getContext('2d')!.drawImage(video, (videoWidth - cut) / 2, 0, cut, videoHeight, 0, 0, w, h);
    pen.imageSmoothingQuality = 'high';
    pen.drawImage(small, 0, 0, w, h, 0, 0, width, height);
    pen.fillStyle = 'rgb(0 0 0 / 0.5)';
    pen.fillRect(0, 0, width, height);
  }
  pen.drawImage(
    video,
    frame.x * videoWidth,
    frame.y * videoHeight,
    frame.width * videoWidth,
    frame.height * videoHeight,
    0,
    (height - inner) / 2,
    width,
    inner,
  );
}
