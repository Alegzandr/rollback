import { type CSSProperties, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import { type Day, hourOf, nearDay, placesOf, positionOf, scaleOf, ticksOf, tickTime } from './days.ts';
import { SmallActions } from './Actions.tsx';
import { Check } from './Delete.tsx';
import { clock, date, exact } from './format.ts';
import { arrange, clickClip, useIsPicked } from './pick.ts';
import { appName, t } from './text.ts';
import { Reel, reelShape } from './Reel.tsx';
import { Thumbnail } from './Thumbnail.tsx';
import { useArrows } from './useArrows.ts';
import { MARGIN, type Shown, useJump, useScroll } from './useScroll.ts';

/** A clip, in pixels: larger on a large window. */
const CARD = [200, 320] as const;
const CARD_SHARE = 0.15;
/** The text under a picture, and the space around a line. */
const AROUND = 56;
const GAP = 4;
/** The name of the day. */
const LABEL = 136;
/** Room needed for the time alone ("23:42" or "11:42 PM"), then for the star next to it. */
const TIME_ROOM = clock(0).length > 5 ? 60 : 40;
const STAR_ROOM = TIME_ROOM + 24;
const CHECK_ROOM = 36;

/** The most recent day in large, then every other day on a line, each clip at its time. */
export function Timeline(shown: Shown) {
  const { days, onDay } = shown;
  const [ref, viewport] = useScroll();
  const head = useRef<HTMLDivElement>(null);
  const [headHeight, setHeadHeight] = useState(0);
  const inside = viewport.width - 54;
  const shape = reelShape(days[0]!, inside, viewport.height);
  // The oldest clips of a long day do not fit in the reel: they get the first line.
  const others = useMemo(() => {
    const rest = { ...days[0]!, clips: days[0]!.clips.slice(shape.count) };
    return rest.clips.length > 0 ? [rest, ...days.slice(1)] : days.slice(1);
  }, [days, shape.count]);
  // Days go from the most recent, but inside each one clips go from the oldest.
  useEffect(() => {
    const reel = days[0]!.clips.slice(0, shape.count);
    arrange([reel, ...others.map((day) => day.clips)].flatMap((clips) => clips.toReversed()));
    return () => arrange(null);
  }, [days, others, shape.count]);
  const scale = useMemo(() => scaleOf(others), [others]);
  const width = Math.max(0, inside - LABEL);
  const card = Math.round(Math.min(CARD[1], Math.max(CARD[0], width * CARD_SHARE)));
  const picture = Math.round((card * 9) / 16);
  const row = picture + AROUND;
  // A card placed at the last minute of the scale must fit.
  const at = (hour: number) => positionOf(scale, hour) * (width - card);
  const ticks = ticksOf(scale, width - card);
  const top = viewport.top - headHeight;
  const first = Math.max(0, Math.floor((top - MARGIN) / row));
  const last = Math.ceil((top + viewport.height + MARGIN) / row);

  // The day under the title: the one of the reel, then of the first line that shows.
  const jumped = useJump(ref, viewport, shown, (day) =>
    day.time === days[0]!.time ? 0 : headHeight + others.findIndex((other) => other.time === day.time) * row,
  );
  const scrolled = (top < -headHeight / 2 ? undefined : others[Math.max(0, Math.floor(top / row + 0.5))]) ?? days[0]!;
  const current = jumped ?? scrolled;
  useEffect(() => onDay(current), [current, onDay]);

  useLayoutEffect(() => {
    const element = head.current!;
    const measure = () => setHeadHeight(element.offsetHeight);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [viewport.width > 0]);

  useArrows(ref);

  return (
    <main className="scroll timeline" ref={ref}>
      <div ref={head}>
        {viewport.width > 0 && <Reel day={days[0]!} width={inside} shape={shape} />}
      </div>
      {others.length > 0 && (
        <>
          <div className="hours">
            {ticks.map((hour) => (
              <span key={hour} style={{ left: LABEL + at(hour) }}>
                {date(tickTime(hour), { hour: 'numeric' })}
              </span>
            ))}
          </div>
          <div className="days" style={{ height: others.length * row, '--picture': `${picture}px` } as CSSProperties}>
            {width > 0 &&
              others
                .slice(first, last)
                .map((day, index) => (
                  <Row key={day.time} day={day} earlier={day.time === days[0]!.time} top={(first + index) * row} height={row} at={at} width={width} card={card} />
                ))}
          </div>
        </>
      )}
    </main>
  );
}

interface RowProps {
  day: Day;
  /** The start of the day whose end is in the reel. */
  earlier: boolean;
  top: number;
  height: number;
  at: (hour: number) => number;
  width: number;
  card: number;
}

function Row({ day, earlier, top, height, at, width, card }: RowProps) {
  const [title, subtitle] = dayTitle(day.time);
  const clips = day.clips.toReversed();
  const places = placesOf(
    clips.map((clip) => at(hourOf(clip.takenAt))),
    width,
    card,
    GAP,
  );
  return (
    <section className="day" style={{ top, height }}>
      <h2 style={{ width: LABEL }}>
        {title}
        <span className="muted">{earlier ? t.earlier : subtitle || t.clipCount(clips.length)}</span>
      </h2>
      <div className="track">
        {clips.map((clip, index) => (
          <Card key={clip.id} clip={clip} {...places[index]!} card={card} end={width} />
        ))}
      </div>
    </section>
  );
}

interface CardProps {
  clip: Clip;
  left: number;
  width: number;
  /** Its width when nothing narrows it. */
  card: number;
  /** Where the line ends. */
  end: number;
}

function Card({ clip, left, width, card, end }: CardProps) {
  const [over, setOver] = useState(false);
  const [focused, setFocused] = useState(false);
  const picked = useIsPicked(clip.id);
  const time = clock(clip.takenAt);
  const app = appName(clip.app);
  const state = clip.missing ? t.missing.toLowerCase() : clip.adjusted ? exact(clip.duration) : null;
  // Narrowed by its neighbors, a clip opens over them.
  const shown = over ? card : width;
  return (
    <div
      className={['clip', clip.missing && 'missing', picked && 'picked', width < card && 'narrowed'].filter(Boolean).join(' ')}
      style={{ left: Math.min(left, end - shown), width: shown, zIndex: over ? 1 : undefined }}
      data-menu={clip.id}
      onMouseEnter={() => setOver(true)}
      onMouseLeave={() => setOver(false)}
      onFocus={() => (setOver(true), setFocused(true))}
      onBlur={() => (setOver(false), setFocused(false))}
    >
      <button
        type="button"
        className="clip-button"
        aria-label={[t.clipName(app, time), state].filter(Boolean).join(', ')}
        data-clip={clip.id}
        aria-disabled={clip.missing}
        onClick={(event) => clickClip(clip, event)}
      >
        <Thumbnail clip={clip} focused={focused} browsable />
        {shown >= TIME_ROOM && (
          <span className="clip-text">
            <span className="name">{time}</span>
            <span className="muted ellipsis">{state ? `${app}, ${state}` : app}</span>
          </span>
        )}
      </button>
      {shown >= CHECK_ROOM && <Check clip={clip} />}
      {shown >= STAR_ROOM && <SmallActions clip={clip} adjust />}
    </div>
  );
}

/** "Today", or "Saturday 26" with its month under it. */
export function dayTitle(time: number): [string, string] {
  const near = nearDay(time);
  if (near) return [t[near], ''];
  const title = `${date(time, { weekday: 'long' })} ${new Date(time).getDate()}`;
  return [capital(title), date(time, { month: 'long', year: yearOf(time) })];
}

/** "Today", or "Saturday, December 26". */
export function dayLine(time: number): string {
  const near = nearDay(time);
  if (near) return t[near];
  return capital(date(time, { weekday: 'long', day: 'numeric', month: 'long', year: yearOf(time) }));
}

export const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);
/** Only said when it is not this one. */
export const yearOf = (time: number) => (new Date(time).getFullYear() === new Date().getFullYear() ? undefined : 'numeric');
