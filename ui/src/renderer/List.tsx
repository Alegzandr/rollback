import { useCallback, useEffect, useMemo, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import type { Day } from './days.ts';
import { clock, date, duration, size } from './format.ts';
import { Icon } from './Icon.tsx';
import { openClip } from './open.ts';
import { call, go, useStore } from './store.ts';
import { appName, t } from './text.ts';
import { Thumbnail } from './Thumbnail.tsx';
import { dayTitle } from './Timeline.tsx';
import { MARGIN, useScroll } from './useScroll.ts';

const ROW = 48;
const DAY = 33;
const MONTHS_SHOWN = 4;

type Line = { top: number; day: Day; clip?: Clip };

/** The titles of the days and the clips, one after the other, with their position. */
function linesOf(days: Day[]): { lines: Line[]; height: number } {
  const lines: Line[] = [];
  let top = 0;
  for (const day of days) {
    lines.push({ top, day });
    top += DAY;
    for (const clip of day.clips) {
      lines.push({ top, day, clip });
      top += ROW;
    }
  }
  return { lines, height: top };
}

/** The first line at or after a position. */
function lineAt(lines: Line[], top: number): number {
  let [low, high] = [0, lines.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (lines[middle]!.top < top) low = middle + 1;
    else high = middle;
  }
  return low;
}

export function ClipList({ days, clips }: { days: Day[]; clips: Clip[] }) {
  const [ref, viewport] = useScroll();
  const { lines, height } = useMemo(() => linesOf(days), [days]);
  const selected = useStore((s) => s.ui.selected);
  const current = clips.find((clip) => clip.id === selected) ?? clips[0]!;

  const show = useCallback(
    (clip: Clip) => {
      go({ selected: clip.id });
      const line = lines.find((other) => other.clip?.id === clip.id);
      const area = ref.current;
      if (!line || !area) return;
      // The title of the day covers the first line.
      if (line.top - DAY < area.scrollTop) area.scrollTop = line.top - DAY;
      else if (line.top + ROW > area.scrollTop + area.clientHeight) area.scrollTop = line.top + ROW - area.clientHeight;
    },
    [lines, ref],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
      if (step) {
        event.preventDefault();
        const next = clips[clips.indexOf(current) + step];
        if (next) show(next);
      } else if (event.key === 'Enter' && !(event.target instanceof HTMLButtonElement)) {
        openClip(current);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [clips, current, show]);

  const months = useMemo(() => {
    const seen = new Map<string, number>();
    for (const line of lines) {
      const name = date(line.day.time, { month: 'long' });
      if (!line.clip && !seen.has(name)) seen.set(name, line.top);
    }
    return [...seen].slice(0, MONTHS_SHOWN);
  }, [lines]);

  const first = lineAt(lines, viewport.top - MARGIN);
  const last = lineAt(lines, viewport.top + viewport.height + MARGIN);
  const pinned = lines[Math.max(0, lineAt(lines, viewport.top + 1) - 1)]!.day;

  return (
    <main className="list-view">
      <section className="card list" aria-label={t.clips}>
        <div className="card-header">
          <h2>{t.byDate}</h2>
          <span className="badge">{clips.length}</span>
          <nav aria-label={t.goToMonth}>
            {months.length > 1 &&
              months.map(([name, top]) => (
                <button key={name} type="button" className="button ghost small" onClick={() => ref.current?.scrollTo({ top })}>
                  {name.charAt(0).toUpperCase() + name.slice(1)}
                </button>
              ))}
          </nav>
        </div>
        <div className="table-head columns">
          <span />
          <span>{t.game}</span>
          <span className="number">{t.time}</span>
          <span className="number">{t.length}</span>
          <span className="number">{t.size}</span>
          <span>{t.status}</span>
        </div>
        <div className="scroll" ref={ref}>
          <h3 className="pinned">{dayLine(pinned)}</h3>
          <div style={{ height: height - DAY, position: 'relative' }}>
            {lines.slice(first, last).map((line) =>
              line.clip ? (
                <ClipLine key={line.clip.id} clip={line.clip} top={line.top - DAY} selected={line.clip === current} />
              ) : (
                <h3 key={`day-${line.day.time}`} style={{ top: line.top - DAY, height: DAY }}>
                  {dayLine(line.day)}
                </h3>
              ),
            )}
          </div>
        </div>
      </section>
      <Aside clip={current} />
    </main>
  );
}

const dayLine = (day: Day) => dayTitle(day.time).filter(Boolean).join(' ');

function ClipLine({ clip, top, selected }: { clip: Clip; top: number; selected: boolean }) {
  return (
    <button
      type="button"
      className={clip.missing ? 'line columns missing' : 'line columns'}
      style={{ top }}
      aria-pressed={selected}
      onClick={() => go({ selected: clip.id })}
      onDoubleClick={() => openClip(clip)}
    >
      <Thumbnail clip={clip} playing={false} />
      <span className="strong ellipsis">{appName(clip.app)}</span>
      <span className="number">{clock(clip.takenAt)}</span>
      <span className="number">{duration(clip.duration)}</span>
      <span className="number">{size(clip.size)}</span>
      <Badge clip={clip} />
    </button>
  );
}

function Badge({ clip }: { clip: Clip }) {
  if (clip.missing) return <span className="muted">{t.missing}</span>;
  if (clip.favorite) return <span className="badge success">{t.favorite}</span>;
  if (clip.edited) return <span className="badge">{t.edited}</span>;
  return <span className="muted">-</span>;
}

function Aside({ clip }: { clip: Clip }) {
  const [over, setOver] = useState(false);
  return (
    <aside className="card" aria-label={t.preview}>
      <div onMouseEnter={() => setOver(true)} onMouseLeave={() => setOver(false)}>
        <Thumbnail key={clip.id} clip={clip} playing={over} />
      </div>
      <div className="aside-text">
        <div className="grow">
          <h2 className="ellipsis">{t.clipName(appName(clip.app), clock(clip.takenAt))}</h2>
          <div className="muted">{clip.missing ? t.missing : `${duration(clip.duration)}, ${size(clip.size)}`}</div>
        </div>
        <Star clip={clip} />
        <button type="button" className="button primary" disabled={clip.missing} onClick={() => openClip(clip)}>
          <Icon name="scissors" size={16} />
          {t.trim}
        </button>
      </div>
      <button
        type="button"
        className="button secondary wide"
        disabled={clip.missing}
        onClick={() => window.rollback.showClip(clip.id)}
      >
        <Icon name="folder-open" size={16} />
        {t.openFolder}
      </button>
    </aside>
  );
}

export function toggleFavorite(clip: Clip): void {
  void call('clip.favorite', { id: clip.id, favorite: !clip.favorite }).catch(() => {});
}

function Star({ clip }: { clip: Clip }) {
  return (
    <button
      type="button"
      className="button secondary square"
      aria-pressed={clip.favorite}
      aria-label={t.favorite}
      title={t.favoriteHelp}
      onClick={() => toggleFavorite(clip)}
    >
      <Icon name="star" filled={clip.favorite} />
    </button>
  );
}
