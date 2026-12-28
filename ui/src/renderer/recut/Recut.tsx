import { type PointerEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { Clip, ClipDetails, Destination, ExportPlan, ExportRequest, Frame } from '../../shared/types.ts';
import { clock, decimal, duration, rate } from '../format.ts';
import { Icon } from '../Icon.tsx';
import { toggleFavorite } from '../List.tsx';
import { SUGGESTED_SECONDS } from '../open.ts';
import { call, getState, go, isActive, on, useStore } from '../store.ts';
import { appName, t } from '../text.ts';
import { Curve, ticksFor } from './curve.ts';
import { defaultFrame } from './frame.ts';
import { Player } from './player.ts';
import { Sound } from './Sound.tsx';
import { Stage } from './Stage.tsx';
import { HANDLE, HEIGHT, type Selection, Strip } from './strip.ts';

const DESTINATIONS: Destination[] = ['original', 'discord', 'youtube', 'x', 'vertical'];
const WIDE = 16 / 9;
/** Same tolerance as in services/src/export.rs. */
const NARROW = WIDE * 0.98;
const STEP = 0.1;
const SHORTEST = 0.5;
/** Pixels around a handle that still catch it. */
const GRAB = 8;
const TICK_GAP = 52;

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
        <div className="editor" style={{ height: 289 }} />
      </div>
    );
  }
  return <Editor clip={clip} details={details} onLeave={leave} />;
}

interface HeaderProps {
  clip: Clip;
  onLeave: () => void;
  hint?: string;
  children?: React.ReactNode;
}

function Header({ clip, onLeave, hint, children }: HeaderProps) {
  return (
    <header>
      <button type="button" className="button ghost" onClick={onLeave}>
        <Icon name="chevron-left" size={16} />
        {t.back}
      </button>
      <h2>{t.clipName(appName(clip.app), clock(clip.takenAt))}</h2>
      <span role="status" className="grow muted ellipsis">
        {hint}
      </span>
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
  const destination = useStore((s) => s.ui.destination);
  const pcVolume = useStore((s) => s.ui.pcVolume);
  const micVolume = useStore((s) => s.ui.micVolume);
  const unstretched = useStore((s) => s.ui.unstretched);
  const frames = useStore((s) => s.ui.frames);
  const exports = useStore((s) => s.snapshot!.exports);

  const narrow = details.width / details.height < NARROW;
  const stretch = narrow && !unstretched.includes(sizeOf(details));
  const shape = stretch ? WIDE : details.width / details.height;
  const vertical = destination === 'vertical';
  const frame = vertical ? (frames[sizeOf(details)] ?? defaultFrame(shape)) : null;

  const video = useRef<HTMLVideoElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const microphone = useRef<HTMLAudioElement>(null);
  const figure = useRef<HTMLDivElement>(null);
  const player = useRef<Player>(null);
  const strip = useRef<Strip>(null);
  // Moves with the mouse, without going through React.
  const selection = useRef<Selection>(null!);
  selection.current ??= firstSelection(length);
  const [playing, setPlaying] = useState(false);
  const [suggested, setSuggested] = useState(() => isSuggested(selection.current, length));
  const [stripWidth, setStripWidth] = useState(0);

  const { plan, askPlan } = usePlan(() => request());
  const request = (): ExportRequest => ({
    clipId: clip.id,
    destination,
    start: selection.current.start,
    end: selection.current.end,
    pcVolume,
    micVolume,
    stretch,
    frame,
  });

  const show = useCallback(() => {
    const { start, end } = selection.current;
    strip.current?.select(selection.current);
    if (figure.current) figure.current.textContent = `${decimal(end - start)} s`;
  }, []);

  /** Once a movement is over: what the rest of the screen has to know. */
  const settle = useCallback(() => {
    setSuggested(isSuggested(selection.current, length));
    go({ open: { id: clip.id, ...selection.current } });
  }, [clip.id, length]);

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
    const created = new Strip(element, curve, selection.current);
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
  }, [curve, show]);

  // Made by the engine after the clip, maybe while this screen is already open.
  const waves = useRef<Uint8Array[]>([]);
  useEffect(() => {
    if (!details.ready) return;
    const pictures = new Image();
    pictures.src = `/preview/${clip.id}/strip.jpg`;
    pictures.decode().then(() => strip.current?.setPictures(pictures, details.stripPictures), () => {});
    fetch(`/preview/${clip.id}/waves.bin`)
      .then((answer) => (answer.ok ? answer.arrayBuffer() : Promise.reject()))
      .then((data) => {
        const count = Math.min(2, details.audioTracks) || 1;
        const steps = Math.floor(data.byteLength / count);
        waves.current = Array.from({ length: count }, (_, i) => new Uint8Array(data, i * steps, steps));
        const { pcVolume: pc, micVolume: mic } = getState().ui;
        strip.current?.setSounds({ tracks: waves.current, perSecond: details.wavesPerSecond, volumes: [pc, mic] });
      })
      .catch(() => {});
  }, [clip.id, details.ready, details.audioTracks, details.stripPictures, details.wavesPerSecond]);

  const hasMicrophone = details.audioTracks > 1;
  useEffect(() => {
    player.current?.setMicrophone(details.ready && hasMicrophone ? microphone.current : null);
  }, [details.ready, hasMicrophone]);
  useEffect(() => {
    if (video.current) video.current.volume = pcVolume;
    if (microphone.current) microphone.current.volume = micVolume;
    if (waves.current.length > 0) {
      const volumes = [pcVolume, micVolume];
      strip.current?.setSounds({ tracks: waves.current, perSecond: details.wavesPerSecond, volumes });
    }
  }, [pcVolume, micVolume, details.ready, details.wavesPerSecond]);

  // The estimate follows the choices, and the selection at the end of each movement.
  useEffect(askPlan, [askPlan, destination, stretch, suggested]);

  const seek = (time: number, exact = true) => player.current?.seek(Math.min(length, Math.max(0, time)), exact);

  const moveEdge = (edge: 'start' | 'end', time: number, exact = true) => {
    const { start, end } = selection.current;
    const inside =
      edge === 'start' ? Math.max(0, Math.min(time, end - SHORTEST)) : Math.min(length, Math.max(time, start + SHORTEST));
    selection.current = { ...selection.current, [edge]: inside };
    show();
    askPlan();
    seek(inside, exact);
  };

  const toggle = () => {
    const current = player.current!;
    if (current.playing) return current.pause();
    const { start, end, position } = selection.current;
    if (position < start || position >= end - 0.05) current.seek(start);
    current.play(end);
  };

  const grab = (event: PointerEvent<HTMLCanvasElement>) => {
    if (event.button !== 0) return;
    const target = event.currentTarget;
    const area = target.getBoundingClientRect();
    const x = event.clientX - area.left;
    const edge = (time: number, inner: number) => {
      const at = curve.position(time) * area.width + (inner * HANDLE) / 2;
      return Math.abs(x - at);
    };
    const { start, end } = selection.current;
    const [toStart, toEnd] = [edge(start, 1), edge(end, -1)];
    const near = Math.min(toStart, toEnd) <= HANDLE / 2 + GRAB;
    const kind = !near ? 'position' : toStart < toEnd ? 'start' : 'end';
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

  const startExport = () => void call('export.start', request()).catch(() => {});

  const act = {
    toggle,
    back: (step = STEP) => (seek(selection.current.position - step), settle()),
    forward: (step = STEP) => (seek(selection.current.position + step), settle()),
    start: () => (moveEdge('start', selection.current.position), settle()),
    end: () => (moveEdge('end', selection.current.position), settle()),
  };
  const latest = useRef(act);
  latest.current = act;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey || event.target instanceof HTMLInputElement) return;
      const step = event.shiftKey ? 1 : STEP;
      const run = {
        ' ': () => latest.current.toggle(),
        ArrowLeft: () => latest.current.back(step),
        ArrowRight: () => latest.current.forward(step),
        i: () => latest.current.start(),
        o: () => latest.current.end(),
        Escape: onLeave,
      }[event.key.length === 1 ? event.key.toLowerCase() : event.key];
      if (!run) return;
      event.preventDefault();
      run();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onLeave]);

  const active = exports.filter((item) => item.clipId === clip.id && isActive(item));
  const running = active.find((item) => item.state === 'running') ?? active[0];
  const hint = running
    ? running.state === 'waiting'
      ? t.exportWaiting
      : t.exporting(running.progress)
    : vertical
      ? t.hintFrame
      : suggested
        ? t.hintSuggestion
        : t.hintChanged;
  const refused = plan?.tooLong === true;
  const setFrame = (next: Frame) =>
    go({ frames: { ...getState().ui.frames, [sizeOf(details)]: next } });
  const forget = () => {
    const { [sizeOf(details)]: _, ...others } = getState().ui.frames;
    return others;
  };

  return (
    <div className="recut">
      <Header clip={clip} onLeave={onLeave} hint={hint}>
        {running && (
          <button type="button" className="button ghost" onClick={() => void call('export.cancel', running.id)}>
            {t.cancel}
          </button>
        )}
        <button
          type="button"
          className="button primary"
          disabled={refused || active.some((item) => item.destination === destination)}
          onClick={startExport}
        >
          {t.export}
        </button>
      </Header>
      <Stage video={video} src={`/clip/${clip.id}`} shape={shape} frame={frame} onFrame={setFrame} onClick={toggle} />
      {hasMicrophone && details.ready && <audio ref={microphone} src={`/preview/${clip.id}/microphone.m4a`} preload="auto" />}
      <section className="editor" aria-label={t.chooseSelection}>
        <div className="tools">
          <div className="key-figure" ref={figure} />
          <button type="button" className="icon-button" aria-label={t.stepBack} title={t.stepBack} onClick={() => act.back()}>
            <Icon name="chevron-left" />
          </button>
          <button
            type="button"
            className="icon-button framed"
            aria-label={playing ? t.pause : t.play}
            title={playing ? t.pause : t.play}
            onClick={toggle}
          >
            <Icon name={playing ? 'pause' : 'play'} />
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
          <button type="button" className="button secondary" onClick={act.start}>
            {t.startHere}
          </button>
          <button type="button" className="button secondary" onClick={act.end}>
            {t.endHere}
          </button>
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
                  // A frame drawn on the other shape would not fit.
                  frames: forget(),
                })
              }
            >
              <Icon name="move-horizontal" size={16} />
              {t.stretch}
            </button>
          )}
          {vertical && frames[sizeOf(details)] && (
            <button type="button" className="button ghost" onClick={() => go({ frames: forget() })}>
              {t.recenter}
            </button>
          )}
          <div className="segments" role="group" aria-label={t.exportFor}>
            {DESTINATIONS.map((name) => (
              <button
                key={name}
                type="button"
                aria-pressed={name === destination}
                onClick={() => go({ destination: name })}
              >
                {t[name]}
              </button>
            ))}
          </div>
        </div>
        <div className="ticks">
          {stripWidth > 0 &&
            ticksFor(length, curve, TICK_GAP / stripWidth).map((tick) => (
              <span key={tick.before} style={tick.before === 0 ? undefined : { left: `${tick.position * 100}%` }}>
                {tick.before === 0 ? shortcut : duration(tick.before)}
              </span>
            ))}
        </div>
        <canvas ref={canvas} className="strip" style={{ height: HEIGHT }} onPointerDown={grab} />
        <div className="sounds">
          <Sound label={t.pc} icon="volume-2" mutedIcon="volume-x" volume={pcVolume} onChange={(v) => go({ pcVolume: v })} />
          {hasMicrophone && (
            <Sound label={t.microphone} icon="mic" mutedIcon="mic-off" volume={micVolume} onChange={(v) => go({ micVolume: v })} />
          )}
          <div className={refused ? 'muted outcome refused' : 'muted outcome'} role="status">
            {plan && outcome(plan, destination)}
          </div>
        </div>
      </section>
    </div>
  );
}

function outcome(plan: ExportPlan, destination: Destination): string {
  if (plan.tooLong) return t.tooLong(t[destination], plan.maxLength ?? 0);
  if (destination === 'original') return t.planOriginal(plan.size);
  return t.plan(plan.width, plan.height, Number(rate(plan.fps).replace(',', '.')), plan.size);
}

function firstSelection(length: number): Selection {
  const open = getState().ui.open;
  const suggestion = Math.max(0, length - SUGGESTED_SECONDS);
  if (!open || open.end - open.start < SHORTEST) return { start: suggestion, end: length, position: suggestion };
  // The library rounds the length of a clip.
  const end = Math.min(open.end, length);
  return { start: Math.min(open.start, end - SHORTEST), end, position: Math.min(open.position, length) };
}

const isSuggested = ({ start, end }: Selection, length: number) =>
  Math.abs(start - Math.max(0, length - SUGGESTED_SECONDS)) < 0.05 && Math.abs(end - length) < 0.05;

/** Asks the engine what the file will be. One question at a time, the last one always answered. */
function usePlan(request: () => ExportRequest) {
  const [plan, setPlan] = useState<ExportPlan | null>(null);
  const latest = useRef(request);
  latest.current = request;
  const state = useRef({ asking: false, again: false });
  const askPlan = useCallback(() => {
    const run = async () => {
      if (state.current.asking) {
        state.current.again = true;
        return;
      }
      state.current.asking = true;
      const answer = await call('export.plan', latest.current()).catch(() => null);
      state.current.asking = false;
      setPlan(answer);
      if (state.current.again) {
        state.current.again = false;
        void run();
      }
    };
    void run();
  }, []);
  return { plan, askPlan };
}
