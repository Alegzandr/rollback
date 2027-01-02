import { type CSSProperties, useEffect, useMemo, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import { Banner } from './Banner.tsx';
import { byDay, type Day } from './days.ts';
import { date } from './format.ts';
import { PickedBar } from './Delete.tsx';
import { Icon, type IconName } from './Icon.tsx';
import { reachedLength } from './lengths.ts';
import { ClipList } from './List.tsx';
import { openClip } from './open.ts';
import { usePicking } from './pick.ts';
import { getState, go, useStore } from './store.ts';
import { appName, t } from './text.ts';
import { capital, dayLine, Timeline, yearOf } from './Timeline.tsx';

const NONE: Clip[] = [];

export function Gallery() {
  const loaded = useStore((s) => s.snapshot !== null);
  const all = useStore((s) => s.snapshot?.clips) ?? NONE;
  const view = useStore((s) => s.ui.view);
  const favorites = useStore((s) => s.ui.favorites);
  const chosen = useStore((s) => s.ui.game);
  const inView = useMemo(() => (favorites ? all.filter((clip) => clip.favorite) : all), [all, favorites]);
  const games = useMemo(() => gamesOf(inView), [inView]);
  // Its last clip may have left.
  const game = games.some(([name]) => name === chosen) ? chosen : null;
  const clips = useMemo(() => (game ? inView.filter((clip) => clip.app === game) : inView), [inView, game]);
  const days = useMemo(() => byDay(clips), [clips]);

  const [seen, setSeen] = useState<Day | null>(null);
  const [jump, setJump] = useState<Day | null>(null);
  const top = days.find((other) => other.time === seen?.time) ?? days[0];
  const day = view === 'timeline' ? top : undefined;
  const months = useMemo(() => monthsOf(days), [days]);

  usePicking(clips);
  const picking = useStore((s) => s.picked.size > 0);

  // The clip that was just saved is one key away.
  useEffect(() => {
    if (view !== 'timeline' || !clips[0]) return;
    const latest = clips[0];
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Enter' || getState().picked.size > 0) return;
      if (!(event.target instanceof HTMLButtonElement || event.target instanceof HTMLSelectElement)) openClip(latest);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [clips, view]);

  return (
    <div className={picking ? 'content picking' : 'content'}>
      {picking ? <PickedBar clips={clips} /> : <header className="page-header">
        <div className="heading">
          <h1>{day ? dayLine(day.time) : favorites ? t.favorites : t.clips}</h1>
          <span className="muted">{loaded && clips.length > 0 && t.clipCount((day?.clips ?? clips).length)}</span>
        </div>
        {top && months.size > 1 && (
          <select
            aria-label={t.goToMonth}
            value={monthOf(top.time)}
            onChange={(event) => setJump({ ...months.get(event.target.value)! })}
          >
            {[...months.keys()].map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
        )}
        {games.length > 1 && (
          <select
            aria-label={t.game}
            value={game ?? ''}
            onChange={(event) => go({ game: event.target.value || null, scroll: 0 })}
          >
            <option value="">{t.allGames}</option>
            {games.map(([name, count]) => (
              <option key={name} value={name}>{`${appName(name)} (${count})`}</option>
            ))}
          </select>
        )}
        {clips.length > 0 && (
          <div className="segments" role="group" aria-label={t.view}>
            <Segment view="timeline" icon="gallery-horizontal-end" label={t.timeline} active={view === 'timeline'} />
            <Segment view="list" icon="layout-list" label={t.list} active={view === 'list'} />
          </div>
        )}
        <button type="button" className="button secondary" onClick={() => window.rollback.showFolder()}>
          <Icon name="folder-open" size={16} />
          {t.openFolder}
        </button>
      </header>}
      <Banner />
      {!loaded ? (
        <Loading />
      ) : clips.length === 0 ? (
        <Empty favorites={favorites} anyClip={all.length > 0} />
      ) : view === 'timeline' ? (
        <Timeline key={`${favorites} ${game}`} days={days} onDay={setSeen} jump={jump} />
      ) : (
        <ClipList key={`${favorites} ${game}`} days={days} clips={clips} onDay={setSeen} jump={jump} />
      )}
    </div>
  );
}

const monthOf = (time: number) => capital(date(time, { month: 'long', year: yearOf(time) }));

/** The most recent day of each month. */
function monthsOf(days: Day[]): Map<string, Day> {
  const months = new Map<string, Day>();
  for (const day of days) {
    const name = monthOf(day.time);
    if (!months.has(name)) months.set(name, day);
  }
  return months;
}

/** From the one with the most clips to the one with the fewest. */
function gamesOf(clips: Clip[]): [string, number][] {
  const counts = new Map<string, number>();
  for (const clip of clips) counts.set(clip.app, (counts.get(clip.app) ?? 0) + 1);
  return [...counts].sort((a, b) => b[1] - a[1]);
}

function Segment(props: { view: 'timeline' | 'list'; icon: IconName; label: string; active: boolean }) {
  return (
    <button type="button" aria-pressed={props.active} onClick={() => go({ view: props.view, scroll: 0 })}>
      <Icon name={props.icon} size={16} />
      {props.label}
    </button>
  );
}

function Empty({ favorites, anyClip }: { favorites: boolean; anyClip: boolean }) {
  const { shortcut, clipSeconds } = useStore((s) => s.snapshot!.settings);
  const length = useStore((s) => reachedLength(clipSeconds, s.snapshot!.status));
  if (favorites && anyClip) {
    return (
      <main className="message">
        <Icon name="star" size={32} />
        <h2>{t.noFavorites}</h2>
        <p className="muted">{t.noFavoritesHelp}</p>
        <button type="button" className="button primary" onClick={() => go({ favorites: false })}>
          {t.allClips}
        </button>
      </main>
    );
  }
  return (
    <main className="message">
      <Icon name={favorites ? 'star' : 'film'} size={32} />
      <h2>{favorites ? t.noFavorites : t.noClips}</h2>
      <p className="muted">
        {t.noClipsHelp[0]}
        <kbd>{shortcut.replaceAll('+', ' + ')}</kbd>
        {t.noClipsHelp[1](length)}
      </p>
      <button type="button" className="button secondary" onClick={() => go({ screen: 'settings', scroll: 0 })}>
        {t.changeKey}
      </button>
    </main>
  );
}

/** For the rare case where the library takes time. */
function Loading() {
  return (
    <main aria-busy="true">
      <Blank />
    </main>
  );
}

/** The reel, without its pictures. */
function Blank() {
  return (
    <div className="reel" style={{ '--reel': '288px' } as CSSProperties} aria-hidden="true">
      {[1, 1, 1, 1].map((share, index) => (
        <div key={index} className="slice" style={{ flex: share }}>
          <span className="thumbnail" />
        </div>
      ))}
      <div className="slice latest" style={{ flex: 4 }}>
        <span className="thumbnail" />
      </div>
    </div>
  );
}
