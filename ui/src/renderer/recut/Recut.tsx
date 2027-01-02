import { type PointerEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { type Clip, type ClipDetails, CURVE, type Moment as Kept } from '../../shared/types.ts';
import { clock, decimal, duration, size } from '../format.ts';
import { DeleteButton } from '../Delete.tsx';
import { Export } from '../Export.tsx';
import { settle } from '../history.ts';
import { Icon } from '../Icon.tsx';
import { toggleFavorite } from '../Star.tsx';
import { Selfcut } from '../Selfcut.tsx';
import { isNarrow, sizeOf, WIDE } from '../shape.ts';
import { closed, leaveClip, openingOf, SUGGESTED_SECONDS } from '../open.ts';
import { Picture, preload } from '../Picture.tsx';
import { askToDelete } from '../remove.ts';
import { call, getState, go, on, Refused, setState, useStore } from '../store.ts';
import { appName, shortcutName, t } from '../text.ts';
import { Moment } from '../Thumbnail.tsx';
import { dayOf } from '../days.ts';
import { dayLine } from '../Timeline.tsx';
import { Curve, ticksFor } from './curve.ts';
import { cutNear, lastOf, SHORTEST } from './cuts.ts';
import { Player } from './player.ts';
import { Stage } from './Stage.tsx';
import { HANDLE, HEAD, HEIGHT, OVER, type Selection, Strip } from './strip.ts';

const STEP = 0.1;
/** Pixels around a handle that still catch it. */
const GRAB = 8;
const TICK_GAP = 52;
/** Past this, a player wants to know that it goes on. */
const PATIENCE_MS = 250;
/** The usual lengths, before the shortcut. */
const PRESETS = [15, 30, 60];

export function Recut({ id }: { id: number }) {
  const clip = useStore((s) => s.snapshot?.clips.find((other) => other.id === id));
  const unstretched = useStore((s) => s.ui.unstretched);
  // Asked at the click, and usually here already.
  const [opening] = useState(() => openingOf(id));
  const [details, setDetails] = useState(opening.details);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    opening.answer.then((answer) => setDetails((known) => known ?? answer), () => setFailed(true));
    return () => closed(id);
  }, [id, opening]);
  useEffect(
    () => on('preview', (ready) => ready === id && setDetails((known) => known && { ...known, ready: true })),
    [id],
  );

  const leave = useCallback(() => leaveClip(id), [id]);
  if (!clip) return null;
  if (!details) {
    return (
      <div className="recut">
        <Header clip={clip} onLeave={leave} />
        <Stage
          shape={shapeOf(clip, unstretched)}
          still={<Still clip={clip} browsed={opening.browsed} />}
          problem={failed ? t.clipMissing : null}
        />
        <div className="editor" aria-busy={!failed}>
          <div className="blank" style={{ height: HEIGHT }} />
        </div>
      </div>
    );
  }
  return <Editor clip={clip} details={details} browsed={opening.browsed} onLeave={leave} />;
}

/** Width over height, as shown. */
function shapeOf(size: Pick<Clip, 'width' | 'height'>, unstretched: string[]): number {
  return isNarrow(size) && !unstretched.includes(sizeOf(size)) ? WIDE : size.width / size.height;
}

/** What the gallery showed of the clip, until the video has its first picture. */
function Still({ clip, browsed }: { clip: Clip; browsed: boolean }) {
  const [place] = useState(() => new Curve(clip.duration, CURVE).position(getState().ui.open?.position ?? 0));
  if (!clip.thumbnail) return null;
  // The small one is known already, and holds the place of the other.
  return (
    <>
      <Picture src={`/preview/${clip.preview}/thumbnail.jpg`} />
      {browsed ? <Moment clip={clip} place={place} /> : <Picture src={`/preview/${clip.preview}/poster.jpg`} />}
    </>
  );
}

interface HeaderProps {
  clip: Clip;
  onLeave: () => void;
  /** What is selected is not what the file holds. */
  changed?: boolean;
}

function Header({ clip, onLeave, changed = false }: HeaderProps) {
  return (
    <header>
      <button type="button" className="button ghost" onClick={onLeave}>
        <Icon name="chevron-left" size={16} />
        {t.back}
      </button>
      <div className="heading">
        <h2 className="ellipsis">{appName(clip.app)}</h2>
        <span className="muted ellipsis">{`${dayLine(dayOf(clip.takenAt))}, ${clock(clip.takenAt)}`}</span>
      </div>
      {clip.adjusted && (
        <>
          <Export id={clip.id} blocked={changed ? t.exportKeepFirst : undefined} />
          <Selfcut id={clip.id} blocked={changed ? t.selfcutKeepFirst : undefined} />
        </>
      )}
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
      <button
        type="button"
        className="button secondary square"
        aria-label={t.openFolder}
        title={t.openFolder}
        onClick={() => window.rollback.showClip(clip.id)}
      >
        <Icon name="folder-open" />
      </button>
      <DeleteButton clip={clip} />
    </header>
  );
}

interface EditorProps {
  clip: Clip;
  details: ClipDetails;
  browsed: boolean;
  onLeave: () => void;
}

function Editor({ clip, details, browsed, onLeave }: EditorProps) {
  const length = details.duration;
  const curve = useMemo(() => new Curve(length, details.curve), [length, details.curve]);
  const shortcut = useStore((s) => s.snapshot!.settings.shortcut);
  const unstretched = useStore((s) => s.ui.unstretched);

  const narrow = isNarrow(details);
  const stretch = narrow && !unstretched.includes(sizeOf(details));
  const shape = shapeOf(details, unstretched);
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

  const moment = (): Kept => {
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
    return () => {
      observer.disconnect();
      created.close();
    };
  }, [curve, details.keyFrames, show]);

  // Made by the engine after the clip, maybe while this screen is already open.
  useEffect(() => {
    if (!details.ready) return;
    const pictures = preload(`/preview/${clip.preview}/strip.jpg`);
    const drawable = pictures.decode().catch(() => {});
    const sounds = fetch(`/preview/${clip.preview}/waves.bin`)
      .then((answer) => (answer.ok ? answer.arrayBuffer() : Promise.reject()))
      .then((data) => {
        const count = Math.min(2, details.audioTracks) || 1;
        const steps = Math.floor(data.byteLength / count);
        const tracks = Array.from({ length: count }, (_, i) => new Uint8Array(data, i * steps, steps));
        return { tracks, perSecond: details.wavesPerSecond };
      })
      .catch(() => null);
    // Together: the timeline fills once, not in pieces.
    let over = false;
    void Promise.all([sounds, drawable]).then(([heard]) => {
      if (!over) strip.current?.fill(pictures.naturalWidth > 0 ? pictures : null, details.stripPictures, heard);
    });
    return () => {
      over = true;
    };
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

  /** What the mouse would catch there. Nowhere: the playhead comes to it. */
  const under = (event: PointerEvent, area: DOMRect): 'position' | 'start' | 'end' | null => {
    const { start, end, position } = selection.current;
    const x = event.clientX - area.left;
    const away = (time: number, inner = 0) => Math.abs(x - (curve.position(time) * area.width + (inner * HANDLE) / 2));
    const onPlayhead = away(position) <= HEAD / 2 + GRAB / 2;
    // Above the strip, the playhead is alone: it can be caught even in front of a handle.
    if (event.clientY - area.top < OVER) return onPlayhead ? 'position' : null;
    const [toStart, toEnd] = [away(start, 1), away(end, -1)];
    if (Math.min(toStart, toEnd) <= HANDLE / 2 + GRAB) return toStart < toEnd ? 'start' : 'end';
    return onPlayhead ? 'position' : null;
  };

  const point = (event: PointerEvent<HTMLCanvasElement>) => {
    if (event.buttons !== 0) return;
    const caught = under(event, event.currentTarget.getBoundingClientRect());
    event.currentTarget.style.cursor = caught ? 'ew-resize' : '';
    strip.current?.catch(caught === 'position');
  };

  const grab = (event: PointerEvent<HTMLCanvasElement>) => {
    if (event.button !== 0) return;
    const target = event.currentTarget;
    const area = target.getBoundingClientRect();
    const caught = under(event, area);
    const kind = caught ?? 'position';
    strip.current?.catch(kind === 'position');
    // What is caught stays under the mouse where it was caught.
    const offset = caught ? event.clientX - area.left - curve.position(selection.current[caught]) * area.width : 0;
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
    void keep(moment(), isSame([0, length], chosen) ? t.clipIntact : t.keptHelp);
    onLeave();
  };

  /** A start after the end, or the other way round, takes the whole selection along. */
  const mark = (edge: 'start' | 'end') => {
    const { start, end, position } = selection.current;
    if (edge === 'start' && position > end - SHORTEST) {
      selection.current.end = Math.min(length, position + end - start);
    } else if (edge === 'end' && position < start + SHORTEST) {
      selection.current.start = cutNear(details.keyFrames, Math.max(0, position - (end - start)), position);
    }
    moveEdge(edge, position);
    settle();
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
    start: () => mark('start'),
    end: () => mark('end'),
    favorite: () => toggleFavorite(clip),
    remove: () => askToDelete([clip]),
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
        Delete: () => latest.current.remove(),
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
      <Header clip={clip} onLeave={onLeave} changed={!kept} />
      <Stage
        clip={clip.id}
        video={video}
        src={`/clip/${clip.id}?${clip.preview}`}
        shape={shape}
        still={<Still clip={clip} browsed={browsed} />}
        onClick={toggle}
      />
      {hasMicrophone && details.ready && <audio ref={microphone} src={`/preview/${clip.preview}/microphone.m4a`} preload="auto" />}
      <section className="editor" aria-label={t.chooseSelection}>
        <div className="tools">
          <div className="tools-side">
            <div className="figures">
              {/* As wide as its longest value: what follows stays still while the handles move. */}
              <div
                className="key-figure"
                ref={figure}
                style={{ minWidth: `calc(${decimal(length).replace(/\D/g, '').length}ch + 1.1em)` }}
              />
              <div className="weight muted" ref={weight} />
            </div>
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
            <button
              type="button"
              className="button primary"
              title={kept ? t.alreadyKept : isSame([0, length], chosen) ? undefined : t.keepHelp}
              disabled={kept}
              onClick={run}
            >
              {t.keep}
            </button>
          </div>
        </div>
        <div className="ticks">
          {stripWidth > 0 &&
            ticksFor(length, curve, TICK_GAP / stripWidth).map((tick) => (
              <span key={tick.before} style={tick.before === 0 ? undefined : { left: `${tick.position * 100}%` }}>
                {tick.before === 0 ? (clip.adjusted ? t.end : shortcutName(shortcut)) : duration(tick.before)}
              </span>
            ))}
        </div>
        <canvas
          ref={canvas}
          className="strip"
          style={{ height: HEIGHT }}
          onPointerDown={grab}
          onPointerMove={point}
          onPointerLeave={() => strip.current?.catch(false)}
        />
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
async function keep(moment: Kept, outcome: string): Promise<void> {
  // What was offered before is behind: the line is for this moment.
  settle();
  // Usually over before anyone wonders: nothing flashes then.
  const timer = setTimeout(() => setState({ news: { title: t.keeping, text: t.keepingHelp, pending: true } }), PATIENCE_MS);
  try {
    const bytes = await call('moment.keep', moment);
    setState({ news: { title: t.kept(bytes), text: outcome, kept: moment.clipId } });
  } catch (error) {
    const reasons: Record<string, string> = {
      diskFull: t.keepDiskFull,
      clipMissing: t.clipMissing,
      clipBusy: t.clipBusy,
      recycleFailed: t.recycleFailed,
    };
    const code = error instanceof Refused ? error.code : '';
    const again = code !== 'clipMissing' && { retry: () => void keep(moment, outcome) };
    setState({ failure: { title: reasons[code] ?? t.keepFailed, text: again ? t.clipIntact : '', ...again }, news: null });
  } finally {
    clearTimeout(timer);
  }
}
