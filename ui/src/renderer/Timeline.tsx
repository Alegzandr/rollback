import { type CSSProperties, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import { type Day, hourOf, nearDay, placesOf, positionOf, scaleOf, ticksOf, tickTime } from './days.ts';
import { clock, date } from './format.ts';
import { openClip } from './open.ts';
import { appName, t } from './text.ts';
import { Reel } from './Reel.tsx';
import { Thumbnail } from './Thumbnail.tsx';
import { MARGIN, useScroll } from './useScroll.ts';

/** A clip, in pixels: larger on a large window. */
const CARD = [208, 320] as const;
const CARD_SHARE = 0.15;
/** The text under a picture, and the space around a line. */
const AROUND = 71;
const GAP = 4;
/** The name of the day. */
const LABEL = 136;
/** Room needed for the time alone ("23:42" or "11:42 PM"), then for a badge next to it. */
const TIME_ROOM = clock(0).length > 5 ? 60 : 40;
const BADGE_ROOM = TIME_ROOM + 72;

/** The most recent day in large, then every other day on a line, each clip at its time. `onDay`
 * says which one is on top. */
export function Timeline({ days, onDay }: { days: Day[]; onDay: (day: Day) => void }) {
  const [ref, viewport] = useScroll();
  const head = useRef<HTMLDivElement>(null);
  const [headHeight, setHeadHeight] = useState(0);
  const others = days.slice(1);
  const scale = useMemo(() => scaleOf(days.slice(1)), [days]);
  const inside = viewport.width - 54;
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
  const current = days[top < -headHeight / 2 ? 0 : Math.max(0, Math.floor(top / row + 0.5)) + 1] ?? days[0]!;
  useEffect(() => onDay(current), [current, onDay]);

  useLayoutEffect(() => {
    const element = head.current!;
    const observer = new ResizeObserver(() => setHeadHeight(element.offsetHeight));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return (
    <main className="scroll timeline" ref={ref}>
      <div ref={head}>
        {viewport.width > 0 && <Reel day={days[0]!} width={inside} windowHeight={viewport.height} />}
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
                  <Row key={day.time} day={day} top={(first + index) * row} height={row} at={at} width={width} card={card} />
                ))}
          </div>
        </>
      )}
    </main>
  );
}

interface RowProps {
  day: Day;
  top: number;
  height: number;
  at: (hour: number) => number;
  width: number;
  card: number;
}

function Row({ day, top, height, at, width, card }: RowProps) {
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
        <span className="muted">{subtitle || t.clipCount(clips.length)}</span>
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
  const time = clock(clip.takenAt);
  const app = appName(clip.app);
  const state = clip.missing ? t.missing : clip.favorite ? t.favorite : clip.edited ? t.edited : null;
  // Narrowed by its neighbors, a clip opens over them.
  const shown = over ? card : width;
  return (
    <button
      type="button"
      className={clip.missing ? 'clip missing' : 'clip'}
      style={{ left: Math.min(left, end - shown), width: shown, zIndex: over ? 1 : undefined }}
      aria-label={[t.clipName(app, time), state].filter(Boolean).join(', ')}
      disabled={clip.missing}
      onClick={() => openClip(clip)}
      onMouseEnter={() => setOver(true)}
      onMouseLeave={() => setOver(false)}
      onFocus={() => setOver(true)}
      onBlur={() => setOver(false)}
    >
      <Thumbnail clip={clip} playing={over} />
      {shown >= TIME_ROOM && (
        <span className="clip-text">
          <span>
            <b>{time}</b>
            {state && shown >= BADGE_ROOM && (
              <span className={clip.favorite && !clip.missing ? 'badge success' : 'badge'}>{state}</span>
            )}
          </span>
          <span className="muted ellipsis">{app}</span>
        </span>
      )}
    </button>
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

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);
/** Only said when it is not this one. */
const yearOf = (time: number) => (new Date(time).getFullYear() === new Date().getFullYear() ? undefined : 'numeric');
