import { Icon, type IconName } from './Icon.tsx';
import { Logo } from './Logo.tsx';
import { prepareSettings } from './Settings.tsx';
import { go, useStore } from './store.ts';
import { t } from './text.ts';

/** The menu is in the title bar: the whole width under it goes to the clips. */
export function TopBar() {
  const clips = useStore((s) => s.snapshot?.clips);
  const space = useStore((s) => s.snapshot?.space);
  const screen = useStore((s) => s.ui.screen);
  const favorites = useStore((s) => s.ui.favorites);
  const full = space !== undefined && space.used > space.limit;
  const inGallery = screen === 'gallery';
  return (
    <header className="top-bar">
      <Logo />
      <nav aria-label={t.menu}>
        <Entry
          icon="film"
          label={t.clips}
          count={clips?.length}
          active={inGallery && !favorites}
          onClick={() => go({ screen: 'gallery', favorites: false, scroll: 0 })}
        />
        <Entry
          icon="star"
          label={t.favorites}
          count={clips?.filter((clip) => clip.favorite).length}
          active={inGallery && favorites}
          onClick={() => go({ screen: 'gallery', favorites: true, scroll: 0 })}
        />
        <Entry
          icon="settings"
          label={t.settings}
          active={!inGallery}
          onNear={prepareSettings}
          onClick={() => go({ screen: 'settings', scroll: 0 })}
        />
      </nav>
      {space && (
        <button
          type="button"
          className={full ? 'space full' : 'space'}
          title={t.spaceHelp}
          onClick={() => go({ screen: 'settings', scroll: 0 })}
        >
          <span className="figure">{t.spaceUsed(space.used, space.limit)}</span>
          <div className="gauge" role="meter" aria-label={t.space} aria-valuenow={space.used} aria-valuemax={space.limit}>
            <div style={{ width: `${Math.min(100, (space.used / space.limit) * 100)}%` }} />
          </div>
        </button>
      )}
    </header>
  );
}

interface EntryProps {
  icon: IconName;
  label: string;
  count?: number | undefined;
  active: boolean;
  /** The mouse or the keyboard reaches it. */
  onNear?: () => void;
  onClick: () => void;
}

function Entry({ icon, label, count, active, onNear, onClick }: EntryProps) {
  return (
    <button type="button" className="entry" aria-current={active ? 'page' : undefined} onPointerEnter={onNear} onFocus={onNear} onClick={onClick}>
      <Icon name={icon} />
      {label}
      {count !== undefined && <span className="count">{count}</span>}
    </button>
  );
}
