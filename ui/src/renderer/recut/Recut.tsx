import { type PointerEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { type Clip, type ClipDetails, type Destination, DESTINATIONS, type ExportRequest, type Frame } from '../../shared/types.ts';
import { clock, decimal, duration } from '../format.ts';
import { Icon } from '../Icon.tsx';
import { toggleFavorite } from '../Star.tsx';
import { SUGGESTED_SECONDS } from '../open.ts';
import { call, getState, go, isActive, on, useStore } from '../store.ts';
import { appName, t } from '../text.ts';
import { dayOf } from '../days.ts';
import { dayLine } from '../Timeline.tsx';
import { Curve, ticksFor } from './curve.ts';
import { cutNear, lastOf, SHORTEST } from './cuts.ts';
import { defaultFrame } from './frame.ts';
import { Player } from './player.ts';
import { Stage } from './Stage.tsx';
import { ExportPanel, type Plans } from './ExportPanel.tsx';
import { HANDLE, HEIGHT, type Selection, Strip } from './strip.ts';

const WIDE = 16 / 9;
/** Same tolerance as in services/src/export.rs. */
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
        <div className="workbench">
          <div className="stage">
            {failed && (
              <div className="message" role="alert">
                <p>{t.clipMissing}</p>
              </div>
            )}
          </div>
          <aside className="export-panel" />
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
}

function Header({ clip, onLeave }: HeaderProps) {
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
  const ownFrame = frames[sizeOf(details)] ?? defaultFrame(shape);
  const frame = vertical ? ownFrame : null;

  const video = useRef<HTMLVideoElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const microphone = useRef<HTMLAudioElement>(null);
  const figure = useRef<HTMLDivElement>(null);
  const player = useRef<Player>(null);
  const strip = useRef<Strip>(null);
  // Moves with the mouse, without going through React.
  const selection = useRef<Selection>(null!);
  selection.current ??= firstSelection(length, details.keyFrames);
  const [playing, setPlaying] = useState(false);
  const [chosen, setChosen] = useState<Selection>(selection.current);
  const [stripWidth, setStripWidth] = useState(0);

  const { plans, askPlans } = usePlans((name) => request(name));
  const request = (name: Destination): ExportRequest => ({
    clipId: clip.id,
    destination: name,
    start: selection.current.start,
    end: selection.current.end,
    pcVolume,
    micVolume,
    stretch,
    frame: name === 'vertical' ? ownFrame : null,
  });

  const show = useCallback(() => {
    const { start, end } = selection.current;
    strip.current?.select(selection.current);
    if (figure.current) figure.current.textContent = `${decimal(end - start)} s`;
  }, []);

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
  const waves = useRef<Uint8Array[]>([]);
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
        waves.current = Array.from({ length: count }, (_, i) => new Uint8Array(data, i * steps, steps));
        const { pcVolume: pc, micVolume: mic } = getState().ui;
        strip.current?.setSounds({ tracks: waves.current, perSecond: details.wavesPerSecond, volumes: [pc, mic] });
      })
      .catch(() => {});
  }, [clip.preview, details.ready, details.audioTracks, details.stripPictures, details.wavesPerSecond]);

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
  useEffect(askPlans, [askPlans, stretch, chosen.start, chosen.end]);

  const seek = (time: number, exact = true) => player.current?.seek(Math.min(length, Math.max(0, time)), exact);

  const moveEdge = (edge: 'start' | 'end', time: number, exact = true) => {
    const { start, end } = selection.current;
    const inside =
      edge === 'start'
        ? cutNear(details.keyFrames, time, end - SHORTEST)
        : Math.min(length, Math.max(time, start + SHORTEST));
    selection.current = { ...selection.current, [edge]: inside };
    show();
    askPlans();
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

  const active = exports.filter((item) => item.clipId === clip.id && isActive(item));
  const running = active.find((item) => item.state === 'running') ?? active[0];
  const kept = clip.adjusted && isSame([0, length], chosen);
  const order = (name: Destination) => call('export.start', request(name)).catch(() => {});
  const run = () => {
    if (destination !== 'moment') return void order(destination);
    // The recording is about to be replaced: an export must not be reading it.
    if (kept || active.length > 0) return;
    void order('moment');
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
  const setFrame = (next: Frame) =>
    go({ frames: { ...getState().ui.frames, [sizeOf(details)]: next } });
  const forget = () => {
    const { [sizeOf(details)]: _, ...others } = getState().ui.frames;
    return others;
  };

  return (
    <div className="recut">
      <Header clip={clip} onLeave={onLeave} />
      <div className="workbench">
        <Stage video={video} src={`/clip/${clip.id}?${clip.preview}`} shape={shape} frame={frame} onFrame={setFrame} onClick={toggle} />
        <ExportPanel
          plans={plans}
          hasMicrophone={hasMicrophone}
          running={running}
          waiting={destination === 'moment' ? active.length > 0 : active.some((item) => item.destination === destination)}
          kept={kept}
          onRun={run}
        />
      </div>
      {hasMicrophone && details.ready && <audio ref={microphone} src={`/preview/${clip.preview}/microphone.m4a`} preload="auto" />}
      <section className="editor" aria-label={t.chooseSelection}>
        <div className="tools">
          <div className="tools-side">
            <div className="key-figure" ref={figure} />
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
            <button type="button" className="button secondary" onClick={act.start}>
              {t.startHere}
              <kbd>I</kbd>
            </button>
            <button type="button" className="button secondary" onClick={act.end}>
              {t.endHere}
              <kbd>O</kbd>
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

/** Asks the engine what each file would be. One round at a time, the last one always answered. */
function usePlans(request: (destination: Destination) => ExportRequest) {
  const [plans, setPlans] = useState<Plans>({});
  const latest = useRef(request);
  latest.current = request;
  const state = useRef({ asking: false, again: false });
  const askPlans = useCallback(() => {
    const run = async () => {
      if (state.current.asking) {
        state.current.again = true;
        return;
      }
      state.current.asking = true;
      const ask = async (name: Destination) => [name, await call('export.plan', latest.current(name))] as const;
      const answers = await Promise.all(DESTINATIONS.map(ask)).catch(() => []);
      state.current.asking = false;
      setPlans(Object.fromEntries(answers));
      if (state.current.again) {
        state.current.again = false;
        void run();
      }
    };
    void run();
  }, []);
  return { plans, askPlans };
}
