import { useCallback, useEffect, useMemo } from 'react';
import type { Clip } from '../shared/types.ts';
import type { Day } from './days.ts';
import { SmallActions } from './Actions.tsx';
import { Check } from './Delete.tsx';
import { clock, lengthOf, size } from './format.ts';
import { LargeClip } from './LargeClip.tsx';
import { openClip } from './open.ts';
import { preload } from './Picture.tsx';
import { pickBetween, picksWith, startFrom, useIsPicked } from './pick.ts';
import { getState, go, useStore } from './store.ts';
import { appName, t } from './text.ts';
import { Thumbnail } from './Thumbnail.tsx';
import { dayLine } from './Timeline.tsx';
import { MARGIN, type Shown, useJump, useScroll } from './useScroll.ts';

const ROW = 60;
const DAY = 33;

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

export function ClipList({ clips, ...shown }: Shown & { clips: Clip[] }) {
  const { days, onDay } = shown;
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
      if (event.target instanceof HTMLSelectElement) return;
      const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
      if (step) {
        event.preventDefault();
        const next = clips[clips.indexOf(current) + step];
        if (next && event.shiftKey) pickBetween(current.id, next.id);
        if (next) show(next);
      } else if (event.key === 'Enter' && getState().picked.size === 0 && !(event.target instanceof HTMLButtonElement)) {
        openClip(current);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [clips, current, show]);

  // The next ones, in both ways, show as soon as an arrow is pressed.
  useEffect(() => {
    const index = clips.indexOf(current);
    for (const clip of [clips[index - 1], clips[index + 1]]) {
      if (clip?.thumbnail) preload(`/preview/${clip.preview}/poster.jpg`);
    }
  }, [clips, current]);

  const first = lineAt(lines, viewport.top - MARGIN);
  const last = lineAt(lines, viewport.top + viewport.height + MARGIN);
  const pinned = lines[Math.max(0, lineAt(lines, viewport.top + 1) - 1)]!.day;
  const jumped = useJump(ref, viewport, shown, (day) => lines.find((line) => line.day.time === day.time)!.top);
  const onTop = jumped ?? pinned;
  useEffect(() => onDay(onTop), [onTop, onDay]);

  return (
    <main className="list-view">
      <section className="list" aria-label={t.clips}>
        <div className="table-head columns">
          <span />
          <span>{t.game}</span>
          <span className="number">{t.time}</span>
          <span className="number">{t.length}</span>
          <span className="number">{t.size}</span>
        </div>
        <div className="scroll" ref={ref}>
          <h3 className="pinned">{dayLine(pinned.time)}</h3>
          <div style={{ height: height - DAY, position: 'relative' }}>
            {lines.slice(first, last).map((line) =>
              line.clip ? (
                <ClipLine key={line.clip.id} clip={line.clip} top={line.top - DAY} selected={line.clip === current} />
              ) : (
                <h3 key={`day-${line.day.time}`} style={{ top: line.top - DAY, height: DAY }}>
                  {dayLine(line.day.time)}
                </h3>
              ),
            )}
          </div>
        </div>
      </section>
      <aside className="preview" aria-label={t.preview}>
        <LargeClip clip={current} />
      </aside>
    </main>
  );
}

function ClipLine({ clip, top, selected }: { clip: Clip; top: number; selected: boolean }) {
  const picked = useIsPicked(clip.id);
  return (
    <div className={['line', clip.missing && 'missing', picked && 'picked'].filter(Boolean).join(' ')} style={{ top }} data-menu={clip.id}>
      <button
        type="button"
        className="columns"
        aria-pressed={selected}
        onClick={(event) => {
          if (!picksWith(clip, event)) startFrom(clip);
          go({ selected: clip.id });
        }}
        onDoubleClick={() => getState().picked.size === 0 && openClip(clip)}
      >
        <Thumbnail clip={clip} />
        <span className="grow">
          <span className="name ellipsis">{appName(clip.app)}</span>
          {clip.missing && <span className="muted">{t.missing}</span>}
        </span>
        <span className="number">{clock(clip.takenAt)}</span>
        <span className={clip.adjusted ? 'number strong' : 'number'}>
          {lengthOf(clip)}
        </span>
        <span className="number">{size(clip.size)}</span>
      </button>
      <Check clip={clip} />
      <SmallActions clip={clip} />
    </div>
  );
}
