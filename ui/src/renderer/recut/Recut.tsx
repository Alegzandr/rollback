import { type PointerEvent, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { Clip, ClipDetails, Moment } from '../../shared/types.ts';
import { clock, decimal, duration, size } from '../format.ts';
import { Icon } from '../Icon.tsx';
import { toggleFavorite } from '../Star.tsx';
import { SUGGESTED_SECONDS } from '../open.ts';
import { call, getState, go, on, Refused, setState, useStore } from '../store.ts';
import { appName, t } from '../text.ts';
import { dayOf } from '../days.ts';
import { dayLine } from '../Timeline.tsx';
import { Curve, ticksFor } from './curve.ts';
import { cutNear, lastOf, SHORTEST } from './cuts.ts';
import { Player } from './player.ts';
import { Stage } from './Stage.tsx';
import { HANDLE, HEIGHT, type Selection, Strip } from './strip.ts';

const WIDE = 16 / 9;
/** Same tolerance as in services/src/probe.rs. */
const NARROW = WIDE * 0.98;
const STEP = 0.1;
/** Pixels around a handle that still catch it. */
const GRAB = 8;
const TICK_GAP = 52;
/** The usual lengths, before the shortcut. */
const PRESETS = [15, 30, 60];

const sizeOf = (clip: { width: number; height: number }) => `${clip.width}x${clip.height}`;

export function Recut({ id }: { id: number }) {
  const clip = useStore((s) => s.snapshot?.clips.find((other) => other.id === id));
  const [details, setDetails] = useState<ClipDetails | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    call('clip.open', { id }).then(setDetails, () => setFailed(true));
    return () => void call('clip.close').catch(() => {});
  }, [id]);
  useEffect(
    () => on('preview', (ready) => ready === id && setDetails((known) => known && { ...known, ready: true })),
    [id],
  );

  const leave = useCallback(() => go({ open: null }), []);
  if (!clip) return null;
  if (!details) {
    return (
      <div className="recut">
        <Header clip={clip} onLeave={leave} />
        <div className="stage">
          {failed && (
            <div className="message" role="alert">
              <p>{t.clipMissing}</p>
            </div>
          )}
        </div>
        <div className="editor" />
      </div>
    );
  }
  return <Editor clip={clip} details={details} onLeave={leave} />;
}

interface HeaderProps {
  clip: Clip;
  onLeave: () => void;
  children?: ReactNode;
}

function Header({ clip, onLeave, children }: HeaderProps) {
  return (
    <header>
      <button type="button" className="button ghost" onClick={onLeave}>
        <Icon name="chevron-left" size={16} />
        {t.back}
      </button>
      <h2>{appName(clip.app)}</h2>
      <span className="grow muted">{`${dayLine(dayOf(clip.takenAt))}, ${clock(clip.takenAt)}`}</span>
      <button type="button" className="button ghost" onClick={() => window.rollback.showClip(clip.id)}>
        <Icon name="folder-open" size={16} />
        {t.openFolder}
      </button>
      <button
        type="button"
        className="button secondary"
        aria-pressed={clip.favorite}
        title={t.favoriteHelp}
        onClick={() => toggleFavorite(clip)}
      >
        <Icon name="star" size={16} filled={clip.favorite} />
        {t.favorite}
      </button>
      {children}
    </header>
  );
}

function Editor({ clip, details, onLeave }: { clip: Clip; details: ClipDetails; onLeave: () => void }) {
  const length = details.duration;
  const curve = useMemo(() => new Curve(length, details.curve), [length, details.curve]);
  const shortcut = useStore((s) => s.snapshot!.settings.shortcut);
  const unstretched = useStore((s) => s.ui.unstretched);

  const narrow = details.width / details.height < NARROW;
  const stretch = narrow && !unstretched.includes(sizeOf(details));
  const shape = stretch ? WIDE : details.width / details.height;
  const video = useRef<HTMLVideoElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const microphone = useRef<HTMLAudioElement>(null);
  const figure = useRef<HTMLDivElement>(null);
  const weight = useRef<HTMLDivElement>(null);
  const player = useRef<Player>(null);
  const strip = useRef<Strip>(null);
  // Moves with the mouse, without going through React.
  const selection = useRef<Selection>(null!);
  selection.current ??= firstSelection(length, details.keyFrames);
  const [playing, setPlaying] = useState(false);
  const [chosen, setChosen] = useState<Selection>(selection.current);
  const [stripWidth, setStripWidth] = useState(0);

  const moment = (): Moment => {
    const { start, end } = selection.current;
    return { clipId: clip.id, start, end, stretch };
  };

  const show = useCallback(() => {
    const { start, end } = selection.current;
    strip.current?.select(selection.current);
    if (figure.current) figure.current.textContent = `${decimal(end - start)} s`;
    if (weight.current) weight.current.textContent = size((clip.size * (end - start)) / length);
  }, [clip.size, length]);

  /** Once a movement is over: what the rest of the screen has to know. */
  const settle = useCallback(() => {
    setChosen(selection.current);
    go({ open: { id: clip.id, ...selection.current } });
  }, [clip.id]);

  useEffect(() => {
    const created = new Player(video.current!, details.keyFrames, selection.current.position);
    created.onTime = (position) => {
      selection.current = { ...selection.current, position };
      strip.current?.select(selection.current);
    };
    created.onPlaying = (now) => {
      setPlaying(now);
      if (!now) settle();
    };
    player.current = created;
    const pause = () => created.pause();
    window.addEventListener('blur', pause);
    return () => {
      window.removeEventListener('blur', pause);
      created.onPlaying = () => {};
      created.close();
    };
  }, [details.keyFrames, settle]);

  useEffect(() => {
    const element = canvas.current!;
    const created = new Strip(element, curve, details.keyFrames, selection.current);
    strip.current = created;
    show();
    const redraw = () => {
      setStripWidth(element.clientWidth);
      created.redraw();
    };
    const observer = new ResizeObserver(redraw);
    observer.observe(element);
    const theme = matchMedia('(prefers-color-scheme: dark)');
    theme.addEventListener('change', redraw);
    return () => {
      observer.disconnect();
      theme.removeEventListener('change', redraw);
      created.close();
    };
  }, [curve, details.keyFrames, show]);

  // Made by the engine after the clip, maybe while this screen is already open.
  useEffect(() => {
    if (!details.ready) return;
    const pictures = new Image();
    pictures.src = `/preview/${clip.preview}/strip.jpg`;
    pictures.decode().then(() => strip.current?.setPictures(pictures, details.stripPictures), () => {});
    fetch(`/preview/${clip.preview}/waves.bin`)
      .then((answer) => (answer.ok ? answer.arrayBuffer() : Promise.reject()))
      .then((data) => {
        const count = Math.min(2, details.audioTracks) || 1;
        const steps = Math.floor(data.byteLength / count);
        const tracks = Array.from({ length: count }, (_, i) => new Uint8Array(data, i * steps, steps));
        strip.current?.setSounds({ tracks, perSecond: details.wavesPerSecond });
      })
      .catch(() => {});
  }, [clip.preview, details.ready, details.audioTracks, details.stripPictures, details.wavesPerSecond]);

  const hasMicrophone = details.audioTracks > 1;
  useEffect(() => {
    player.current?.setMicrophone(details.ready && hasMicrophone ? microphone.current : null);
  }, [details.ready, hasMicrophone]);
  const seek = (time: number, exact = true) => player.current?.seek(Math.min(length, Math.max(0, time)), exact);

  const moveEdge = (edge: 'start' | 'end', time: number, exact = true) => {
    const { start, end } = selection.current;
    const inside =
      edge === 'start'
        ? cutNear(details.keyFrames, time, end - SHORTEST)
        : Math.min(length, Math.max(time, start + SHORTEST));
    selection.current = { ...selection.current, [edge]: inside };
    show();
    // The last picture that stays, not the first that leaves.
    seek(edge === 'start' ? inside : inside - 1 / details.fps, exact);
  };

  const toggle = () => {
    const current = player.current!;
    if (current.playing) return current.pause();
    const { start, end, position } = selection.current;
    if (position < start || position >= end - 0.05) current.seek(start);
    current.play(end);
  };

  /** What the mouse would catch there. */
  const under = (x: number, width: number): 'position' | 'start' | 'end' => {
    const { start, end } = selection.current;
    const away = (time: number, inner: number) => Math.abs(x - (curve.position(time) * width + (inner * HANDLE) / 2));
    const [toStart, toEnd] = [away(start, 1), away(end, -1)];
    if (Math.min(toStart, toEnd) > HANDLE / 2 + GRAB) return 'position';
    return toStart < toEnd ? 'start' : 'end';
  };

  const point = (event: PointerEvent<HTMLCanvasElement>) => {
    if (event.buttons !== 0) return;
    const area = event.currentTarget.getBoundingClientRect();
    const caught = under(event.clientX - area.left, area.width);
    event.currentTarget.style.cursor = caught === 'position' ? '' : 'ew-resize';
  };

  const grab = (event: PointerEvent<HTMLCanvasElement>) => {
    if (event.button !== 0) return;
    const target = event.currentTarget;
    const area = target.getBoundingClientRect();
    const x = event.clientX - area.left;
    const kind = under(x, area.width);
    // The handle stays under the mouse where it was caught.
    const offset = kind === 'position' ? 0 : x - curve.position(selection.current[kind]) * area.width;
    const move = (clientX: number, exact: boolean) => {
      const time = curve.time((clientX - area.left - offset) / area.width);
      if (kind === 'position') seek(time, exact);
      else moveEdge(kind, time, exact);
    };
    const onMove = (now: globalThis.PointerEvent) => move(now.clientX, false);
    if (kind === 'position') move(event.clientX, false);
    target.setPointerCapture(event.pointerId);
    target.addEventListener('pointermove', onMove);
    target.addEventListener(
      'lostpointercapture',
      () => {
        target.removeEventListener('pointermove', onMove);
        seek(player.current!.time);
        settle();
      },
      { once: true },
    );
  };

  const kept = clip.adjusted && isSame([0, length], chosen);
  const run = () => {
    if (kept) return;
    const whole = isSame([0, length], chosen);
    void keep(moment(), whole ? t.clipIntact : t.keptHelp);
    onLeave();
  };

  const pick = (seconds: number) => {
    const start = lastOf(details.keyFrames, length, seconds);
    selection.current = { start, end: length, position: start };
    show();
    seek(start);
    settle();
  };

  const act = {
    toggle,
    back: (step = STEP) => (seek(selection.current.position - step), settle()),
    forward: (step = STEP) => (seek(selection.current.position + step), settle()),
    start: () => (moveEdge('start', selection.current.position), settle()),
    end: () => (moveEdge('end', selection.current.position), settle()),
    favorite: () => toggleFavorite(clip),
    run,
  };
  const latest = useRef(act);
  latest.current = act;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey || event.target instanceof HTMLInputElement) return;
      const step = event.shiftKey ? 1 : STEP;
      const action = {
        ' ': () => latest.current.toggle(),
        ArrowLeft: () => latest.current.back(step),
        ArrowRight: () => latest.current.forward(step),
        i: () => latest.current.start(),
        o: () => latest.current.end(),
        f: () => latest.current.favorite(),
        Enter: () => latest.current.run(),
        Escape: onLeave,
      }[event.key.length === 1 ? event.key.toLowerCase() : event.key];
      if (!action || (event.key === 'Enter' && event.target instanceof HTMLButtonElement)) return;
      event.preventDefault();
      action();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onLeave]);

  const isLast = (seconds: number) =>
    isSame([lastOf(details.keyFrames, length, seconds), length], chosen);
  return (
    <div className="recut">
      <Header clip={clip} onLeave={onLeave}>
        {window.rollback.hasSelfcut && (
          <button type="button" className="button secondary" title={t.selfcutHelp} onClick={() => void openInSelfcut(moment())}>
            <Icon name="square-arrow-out-up-right" size={16} />
            {t.selfcut}
          </button>
        )}
      </Header>
      <Stage video={video} src={`/clip/${clip.id}?${clip.preview}`} shape={shape} onClick={toggle} />
      {hasMicrophone && details.ready && <audio ref={microphone} src={`/preview/${clip.preview}/microphone.m4a`} preload="auto" />}
      <section className="editor" aria-label={t.chooseSelection}>
        <div className="tools">
          <div className="tools-side">
            <div className="key-figure" ref={figure} />
            <div className="weight muted" ref={weight} />
            <div className="segments" role="group" aria-label={t.lastSeconds}>
              {PRESETS.filter((seconds) => seconds < length * 0.9).map((seconds) => (
                <button key={seconds} type="button" aria-pressed={isLast(seconds)} onClick={() => pick(seconds)}>
                  {duration(seconds)}
                </button>
              ))}
              <button type="button" aria-pressed={isLast(length)} onClick={() => pick(length)}>
                {t.whole}
              </button>
            </div>
          </div>
          <button type="button" className="icon-button" aria-label={t.stepBack} title={t.stepBack} onClick={() => act.back()}>
            <Icon name="chevron-left" />
          </button>
          <button
            type="button"
            className="icon-button play"
            aria-label={playing ? t.pause : t.play}
            title={playing ? t.pause : t.play}
            onClick={toggle}
          >
            <Icon name={playing ? 'pause' : 'play'} filled />
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label={t.stepForward}
            title={t.stepForward}
            onClick={() => act.forward()}
          >
            <Icon name="chevron-right" />
          </button>
          <div className="tools-side end">
            {narrow && (
              <button
                type="button"
                className="button secondary"
                aria-pressed={stretch}
                onClick={() =>
                  go({
                    unstretched: stretch
                      ? [...unstretched, sizeOf(details)]
                      : unstretched.filter((size) => size !== sizeOf(details)),
                  })
                }
              >
                <Icon name="move-horizontal" size={16} />
                {t.stretch}
              </button>
            )}
            <button type="button" className="button secondary" onClick={act.start}>
              {t.startHere}
              <kbd>I</kbd>
            </button>
            <button type="button" className="button secondary" onClick={act.end}>
              {t.endHere}
              <kbd>O</kbd>
            </button>
            <button type="button" className="button primary" disabled={kept} onClick={run}>
              {kept ? t.alreadyKept : t.keep}
            </button>
          </div>
        </div>
        <div className="ticks">
          {stripWidth > 0 &&
            ticksFor(length, curve, TICK_GAP / stripWidth).map((tick) => (
              <span key={tick.before} style={tick.before === 0 ? undefined : { left: `${tick.position * 100}%` }}>
                {tick.before === 0 ? (clip.adjusted ? t.end : shortcut) : duration(tick.before)}
              </span>
            ))}
        </div>
        <canvas ref={canvas} className="strip" style={{ height: HEIGHT }} onPointerDown={grab} onPointerMove={point} />
      </section>
    </div>
  );
}

function firstSelection(length: number, cuts: number[]): Selection {
  const open = getState().ui.open;
  const suggestion = lastOf(cuts, length, SUGGESTED_SECONDS);
  if (!open || open.end - open.start < SHORTEST) return { start: suggestion, end: length, position: suggestion };
  // The library rounds the length of a clip.
  const end = Math.min(open.end, length);
  return { start: cutNear(cuts, open.start, end - SHORTEST), end, position: Math.min(open.position, length) };
}

const isSame = ([start, end]: [number, number], selection: Selection) =>
  Math.abs(start - selection.start) < 0.01 && Math.abs(end - selection.end) < 0.01;

/** Goes on once the screen is closed. */
async function keep(moment: Moment, outcome: string): Promise<void> {
  try {
    const bytes = await call('moment.keep', moment);
    setState({ toast: { kind: 'success', title: t.kept(bytes), text: outcome } });
  } catch (error) {
    const reasons: Record<string, string> = {
      diskFull: t.keepDiskFull,
      clipMissing: t.clipMissing,
      clipBusy: t.clipBusy,
      recycleFailed: t.recycleFailed,
    };
    const title = reasons[error instanceof Refused ? error.code : ''] ?? t.keepFailed;
    setState({ toast: { kind: 'failure', title, text: t.clipIntact } });
  }
}

async function openInSelfcut(moment: Moment): Promise<void> {
  const opened = await window.rollback.openInSelfcut(moment);
  const toast = opened
    ? ({ kind: 'success', title: t.selfcutOpened, text: t.selfcutOpenedHelp } as const)
    : ({ kind: 'failure', title: t.selfcutFailed, text: t.clipIntact } as const);
  setState({ toast });
}
