import { useMemo } from 'react';
import type { Clip } from '../shared/types.ts';
import { Banner } from './Banner.tsx';
import { byDay } from './days.ts';
import { Icon, type IconName } from './Icon.tsx';
import { ClipList } from './List.tsx';
import { go, useStore } from './store.ts';
import { t } from './text.ts';
import { Timeline } from './Timeline.tsx';

const NONE: Clip[] = [];

export function Gallery() {
  const loaded = useStore((s) => s.snapshot !== null);
  const all = useStore((s) => s.snapshot?.clips) ?? NONE;
  const view = useStore((s) => s.ui.view);
  const favorites = useStore((s) => s.ui.favorites);
  const clips = useMemo(() => (favorites ? all.filter((clip) => clip.favorite) : all), [all, favorites]);
  const days = useMemo(() => byDay(clips), [clips]);

  return (
    <div className="content">
      <div className="titlebar" />
      <header className="page-header">
        <h1>{favorites ? t.favorites : t.clips}</h1>
        <button type="button" className="button ghost" onClick={() => window.rollback.showFolder()}>
          <Icon name="folder-open" size={16} />
          {t.openFolder}
        </button>
        <div className="segments" role="group" aria-label={t.view}>
          <Segment view="timeline" icon="gallery-horizontal-end" label={t.timeline} active={view === 'timeline'} />
          <Segment view="list" icon="layout-list" label={t.list} active={view === 'list'} />
        </div>
      </header>
      <Banner />
      {!loaded ? (
        <Loading />
      ) : clips.length === 0 ? (
        <Empty favorites={favorites} />
      ) : view === 'timeline' ? (
        <Timeline key={String(favorites)} days={days} clips={clips} />
      ) : (
        <ClipList key={String(favorites)} days={days} clips={clips} />
      )}
    </div>
  );
}

function Segment(props: { view: 'timeline' | 'list'; icon: IconName; label: string; active: boolean }) {
  return (
    <button type="button" aria-pressed={props.active} onClick={() => go({ view: props.view, scroll: 0 })}>
      <Icon name={props.icon} size={16} />
      {props.label}
    </button>
  );
}

function Empty({ favorites }: { favorites: boolean }) {
  const shortcut = useStore((s) => s.snapshot?.settings.shortcut ?? 'F8');
  return (
    <main className="card message">
      <p>{favorites ? t.noFavorites : t.empty(shortcut)}</p>
      <button
        type="button"
        className="button primary"
        onClick={() => go(favorites ? { favorites: false } : { screen: 'settings' })}
      >
        {favorites ? t.allClips : t.changeKey}
      </button>
    </main>
  );
}

/** Same shapes as the timeline, for the rare case where the library takes time. */
function Loading() {
  return (
    <main className="card loading" aria-busy="true">
      {[[96, 24], [24], [180]].map((gaps, index) => (
        <div key={index}>
          <div className="bone" style={{ width: 88, height: 16 }} />
          {gaps.map((gap) => (
            <div key={gap} className="bone" style={{ width: 160, height: 90, marginLeft: gap }} />
          ))}
        </div>
      ))}
    </main>
  );
}
