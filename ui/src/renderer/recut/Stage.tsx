import { type KeyboardEvent, type PointerEvent, type RefObject, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Frame } from '../../shared/types.ts';
import { t } from '../text.ts';
import { drawPreview, moveFrame, pullFrame, VERTICAL } from './frame.ts';

const GAP = 32;
/** Share of the picture that an arrow key moves the frame by. */
const KEY_STEP = 0.02;

interface Props {
  video: RefObject<HTMLVideoElement | null>;
  src: string;
  /** Width over height, as shown. */
  shape: number;
  /** `null`: not a vertical clip. */
  frame: Frame | null;
  onFrame: (frame: Frame) => void;
  onClick: () => void;
}

/** The video, and next to it the vertical clip that it makes. */
export function Stage({ video, src, shape, frame, onFrame, onClick }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [area, setArea] = useState({ width: 0, height: 0 });
  const [failed, setFailed] = useState(false);
  useLayoutEffect(() => {
    const element = ref.current!;
    const measure = () => setArea({ width: element.clientWidth, height: element.clientHeight });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const room = frame ? area.width - 3 * GAP : area.width;
  const height = Math.floor(Math.min(area.height, room / (shape + (frame ? VERTICAL : 0))));
  const width = Math.floor(height * shape);
  const previewWidth = Math.floor(height * VERTICAL);
  const left = Math.floor((area.width - width - (frame ? GAP + previewWidth : 0)) / 2);
  const top = Math.floor((area.height - height) / 2);

  return (
    <div className="stage" ref={ref}>
      <div className="picture" style={{ left, top, width, height }}>
        <video ref={video} src={src} preload="auto" onClick={onClick} onError={() => setFailed(true)} />
        {frame && <FrameTool frame={frame} shape={shape} onFrame={onFrame} />}
      </div>
      {frame && (
        <Preview
          video={video}
          frame={frame}
          shape={shape}
          style={{ left: left + width + GAP, top, width: previewWidth, height }}
        />
      )}
      {failed && (
        <div className="message" role="alert">
          <p>{t.cannotPlay}</p>
        </div>
      )}
    </div>
  );
}

function FrameTool({ frame, shape, onFrame }: { frame: Frame; shape: number; onFrame: (frame: Frame) => void }) {
  const drag = (kind: 'move' | 'left' | 'right') => (event: PointerEvent<HTMLDivElement>) => {
    event.stopPropagation();
    const target = event.currentTarget;
    const picture = target.closest('.picture')!.getBoundingClientRect();
    const [startX, startY] = [event.clientX, event.clientY];
    const move = (now: globalThis.PointerEvent) => {
      const dx = (now.clientX - startX) / picture.width;
      const dy = (now.clientY - startY) / picture.height;
      onFrame(kind === 'move' ? moveFrame(frame, dx, dy, shape) : pullFrame(frame, kind, dx, shape));
    };
    target.setPointerCapture(event.pointerId);
    target.addEventListener('pointermove', move);
    target.addEventListener('lostpointercapture', () => target.removeEventListener('pointermove', move), { once: true });
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const steps: Record<string, [number, number]> = {
      ArrowLeft: [-KEY_STEP, 0],
      ArrowRight: [KEY_STEP, 0],
      ArrowUp: [0, -KEY_STEP],
      ArrowDown: [0, KEY_STEP],
    };
    const step = steps[event.key];
    if (!step) return;
    event.preventDefault();
    // These keys also move the playhead.
    event.stopPropagation();
    onFrame(moveFrame(frame, ...step, shape));
  };
  const percent = (value: number) => `${value * 100}%`;
  return (
    <div
      className="frame"
      tabIndex={0}
      role="group"
      aria-label={t.verticalFrame}
      style={{
        left: percent(frame.x),
        top: percent(frame.y),
        width: percent(frame.width),
        height: percent(frame.height),
      }}
      onPointerDown={drag('move')}
      onKeyDown={onKeyDown}
    >
      <div className="frame-edge" onPointerDown={drag('left')} />
      <div className="frame-edge" onPointerDown={drag('right')} />
    </div>
  );
}

interface PreviewProps {
  video: RefObject<HTMLVideoElement | null>;
  frame: Frame;
  shape: number;
  style: { left: number; top: number; width: number; height: number };
}

function Preview({ video, frame, shape, style }: PreviewProps) {
  const ref = useRef<HTMLCanvasElement>(null);
  const latest = useRef({ frame, shape });
  latest.current = { frame, shape };
  const draw = useRef(() => {});
  useEffect(() => {
    const small = document.createElement('canvas');
    const element = video.current!;
    draw.current = () => drawPreview(ref.current!, small, element, latest.current.frame, latest.current.shape);
    // A paused video gives no new picture: the one on screen is drawn now.
    draw.current();
    let handle = 0;
    // Called for each new picture, and never while nothing moves.
    const onPicture = () => {
      draw.current();
      handle = element.requestVideoFrameCallback(onPicture);
    };
    handle = element.requestVideoFrameCallback(onPicture);
    return () => element.cancelVideoFrameCallback(handle);
  }, [video]);
  const ratio = window.devicePixelRatio;
  const [width, height] = [Math.round(style.width * ratio), Math.round(style.height * ratio)];
  useLayoutEffect(() => {
    const canvas = ref.current!;
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    draw.current();
  }, [width, height, frame, shape]);
  return <canvas ref={ref} className="vertical-preview" role="img" aria-label={t.verticalPreview} style={style} />;
}
