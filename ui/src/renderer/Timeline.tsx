import { useMemo, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import { type Day, hourOf, nearDay, type Scale, scaleOf, ticksOf, tickTime } from './days.ts';
import { clock, date } from './format.ts';
import { openClip } from './open.ts';
import { appName, t } from './text.ts';
import { Thumbnail } from './Thumbnail.tsx';
import { MARGIN, useScroll } from './useScroll.ts';

const ROW = 160;
const CARD = 160;
/** Name of the day, then the paddings around the row. */
const LABEL = 104;
const PADDING = 16;
/** Room needed for the time alone ("23:42" or "11:42 PM"), then for a badge next to it. */
const TIME_ROOM = clock(0).length > 5 ? 60 : 40;
const BADGE_ROOM = TIME_ROOM + 72;

export function Timeline({ days, clips }: { days: Day[]; clips: Clip[] }) {
  const [ref, viewport] = useScroll();
  const scale = useMemo(() => scaleOf(clips), [clips]);
  // The last card must fit after its time.
  const width = Math.max(0, viewport.width - LABEL - 2 * PADDING - CARD);
  const ticks = ticksOf(scale, width);
  const at = (hour: number) => ((hour - scale.start) / scale.length) * width;
  const first = Math.max(0, Math.floor((viewport.top - MARGIN) / ROW));
  const last = Math.ceil((viewport.top + viewport.height + MARGIN) / ROW);

  return (
    <main className="card timeline">
      <div className="table-head">
        <span style={{ width: LABEL }}>{t.day}</span>
        <div className="hours">
          {ticks.map((hour) => (
            <span key={hour} style={{ left: at(hour) }}>
              {date(tickTime(hour), { hour: 'numeric' })}
            </span>
          ))}
        </div>
      </div>
      <div className="scroll" ref={ref}>
        <div style={{ height: days.length * ROW, position: 'relative' }}>
          {width > 0 &&
            days.slice(first, last).map((day, index) => (
              <Row key={day.time} day={day} top={(first + index) * ROW} ticks={ticks} at={at} scale={scale} />
            ))}
        </div>
      </div>
    </main>
  );
}

interface RowProps {
  day: Day;
  top: number;
  ticks: number[];
  at: (hour: number) => number;
  scale: Scale;
}

function Row({ day, top, ticks, at }: RowProps) {
  const [title, subtitle] = dayTitle(day.time);
  // From the oldest to the most recent, which comes on top.
  const clips = day.clips.toReversed().map((clip) => ({ clip, left: at(hourOf(clip.takenAt)) }));
  return (
    <section className="day" style={{ top, height: ROW }}>
      <h2 style={{ width: LABEL }}>
        {title}
        <span className="muted">{subtitle}</span>
      </h2>
      <div className="track">
        {ticks.map((hour) => (
          <div key={hour} className="hour-line" style={{ left: at(hour) }} />
        ))}
        {clips.map(({ clip, left }, index) => (
          <Card key={clip.id} clip={clip} left={left} room={Math.min(CARD, (clips[index + 1]?.left ?? Infinity) - left - 8)} />
        ))}
      </div>
    </section>
  );
}

function Card({ clip, left, room }: { clip: Clip; left: number; room: number }) {
  const [over, setOver] = useState(false);
  const time = clock(clip.takenAt);
  const app = appName(clip.app);
  const state = clip.missing ? t.missing : clip.favorite ? t.favorite : clip.edited ? t.edited : null;
  // Under another card, a clip shows what fits. On top, it shows everything.
  const visible = over ? CARD : room;
  return (
    <button
      type="button"
      className={clip.missing ? 'clip missing' : 'clip'}
      style={{ left, zIndex: over ? 1 : undefined }}
      aria-label={[t.clipName(app, time), state].filter(Boolean).join(', ')}
      disabled={clip.missing}
      onClick={() => openClip(clip)}
      onMouseEnter={() => setOver(true)}
      onMouseLeave={() => setOver(false)}
      onFocus={() => setOver(true)}
      onBlur={() => setOver(false)}
    >
      <Thumbnail clip={clip} playing={over} />
      {visible >= TIME_ROOM && (
        <span className="clip-text" style={{ width: visible }}>
          <span>
            <b>{time}</b>
            {state && visible >= BADGE_ROOM && (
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
