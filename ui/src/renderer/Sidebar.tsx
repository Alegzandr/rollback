import { Icon, type IconName } from './Icon.tsx';
import { Logo } from './Logo.tsx';
import { go, useStore } from './store.ts';
import { t } from './text.ts';

export function Sidebar() {
  const clips = useStore((s) => s.snapshot?.clips);
  const space = useStore((s) => s.snapshot?.space);
  const screen = useStore((s) => s.ui.screen);
  const favorites = useStore((s) => s.ui.favorites);
  const full = space !== undefined && space.used > space.limit;
  const inGallery = screen === 'gallery';
  return (
    <nav className="sidebar" aria-label={t.menu}>
      <Logo />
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
        onClick={() => go({ screen: 'settings', scroll: 0 })}
      />
      {space && (
        <div className={full ? 'space full' : 'space'}>
          <div>
            <span>{t.space}</span>
            <span className="figure">{t.spaceUsed(space.used, space.limit)}</span>
          </div>
          <div className="gauge" role="meter" aria-label={t.space} aria-valuenow={space.used} aria-valuemax={space.limit}>
            <div style={{ width: `${Math.min(100, (space.used / space.limit) * 100)}%` }} />
          </div>
        </div>
      )}
    </nav>
  );
}

interface EntryProps {
  icon: IconName;
  label: string;
  count?: number | undefined;
  active: boolean;
  onClick: () => void;
}

function Entry({ icon, label, count, active, onClick }: EntryProps) {
  return (
    <button type="button" className="entry" aria-current={active ? 'page' : undefined} onClick={onClick}>
      <Icon name={icon} />
      <span className="grow">{label}</span>
      {count !== undefined && <span className="muted">{count}</span>}
    </button>
  );
}
