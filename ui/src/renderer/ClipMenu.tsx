import { type KeyboardEvent, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import { Icon, type IconName } from './Icon.tsx';
import { openClip } from './open.ts';
import { clearPicked, pick, pointed, shownClips, withPicked } from './pick.ts';
import { askToDelete } from './remove.ts';
import { toggleFavorite } from './Star.tsx';
import { getState } from './store.ts';
import { t } from './text.ts';

interface Shown {
  clips: Clip[];
  x: number;
  y: number;
}

interface Item {
  icon: IconName;
  label: string;
  key?: string;
  filled?: boolean;
  run: () => void;
}

/** From the edges of the window. */
const MARGIN = 8;

/** The right click on a clip, or on those picked. Also the menu key, and Shift + F10. */
export function ClipMenu() {
  const [shown, setShown] = useState<Shown | null>(null);
  useEffect(() => {
    const onMenu = (event: MouseEvent) => {
      const target = event.target as Element;
      if (target.closest('dialog, .menu-layer')) return;
      const element = target.closest<HTMLElement>('[data-menu]');
      const id = Number(element?.dataset.menu);
      const byKey = event.button !== 2;
      const inGallery = getState().ui.open === null && getState().ui.screen === 'gallery';
      const clip = getState().snapshot?.clips.find((other) => other.id === id) ?? (byKey && inGallery ? pointed() : undefined);
      if (!clip) return;
      event.preventDefault();
      // As in Windows: what was picked is only kept when the click is on it.
      if (!getState().picked.has(clip.id)) clearPicked();
      const place = byKey && (element ?? document.querySelector(`[data-menu="${clip.id}"]`))?.getBoundingClientRect();
      setShown({
        clips: withPicked(clip),
        x: place ? place.left + MARGIN : event.clientX,
        y: place ? place.top + MARGIN : event.clientY,
      });
    };
    window.addEventListener('contextmenu', onMenu);
    return () => window.removeEventListener('contextmenu', onMenu);
  }, []);
  return shown && <Menu {...shown} onClose={() => setShown(null)} />;
}

/** What the app does with one clip, or with several. */
function itemsOf(clips: Clip[]): Item[] {
  const [clip] = clips as [Clip];
  const favorite = clips.every((other) => other.favorite);
  const inGallery = getState().ui.open === null;
  const star: Item = {
    icon: 'star',
    label: favorite ? t.removeFavorite : t.addFavorite,
    filled: favorite,
    run: () => toggleFavorite(...clips),
  };
  const remove: Item = {
    icon: 'trash-2',
    label: clips.length > 1 ? t.deleteSeveral(clips.length) : t.delete,
    key: t.deleteKey,
    run: () => askToDelete(clips, shownClips()),
  };
  if (clips.length > 1) return [star, remove];
  const folder: Item = { icon: 'folder-open', label: t.openFolder, run: () => window.rollback.showClip(clip.id) };
  if (!inGallery) return [star, folder, remove];
  const select: Item = { icon: 'check', label: t.pick, run: () => pick(clip) };
  // The rest needs its file.
  if (clip.missing) return [star, select, remove];
  return [{ icon: 'scissors', label: t.adjust, run: () => openClip(clip) }, star, folder, select, remove];
}

function Menu({ clips, x, y, onClose }: Shown & { onClose: () => void }) {
  const layer = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const [items] = useState(() => itemsOf(clips));
  const buttons = () => [...menu.current!.querySelectorAll('button')];

  useLayoutEffect(() => {
    layer.current!.showPopover();
    const { style, offsetWidth, offsetHeight } = menu.current!;
    style.left = `${Math.max(MARGIN, Math.min(x, window.innerWidth - offsetWidth - MARGIN))}px`;
    style.top = `${Math.max(MARGIN, Math.min(y, window.innerHeight - offsetHeight - MARGIN))}px`;
    menu.current!.focus();
    window.addEventListener('blur', onClose);
    return () => window.removeEventListener('blur', onClose);
  }, []);

  const onKey = (event: KeyboardEvent) => {
    // The keys of the screen behind it.
    event.stopPropagation();
    const all = buttons();
    const index = all.indexOf(document.activeElement as HTMLButtonElement);
    const next = {
      ArrowDown: (index + 1) % all.length,
      ArrowUp: (index <= 0 ? all.length : index) - 1,
      Home: 0,
      End: all.length - 1,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    all[next]!.focus();
  };
  return (
    <div
      ref={layer}
      className="menu-layer"
      popover="auto"
      onToggle={(event) => event.newState === 'closed' && onClose()}
      onPointerDown={(event) => event.target === event.currentTarget && layer.current!.hidePopover()}
      onKeyDown={onKey}
    >
      <div ref={menu} className="menu" role="menu" tabIndex={-1} style={{ outline: 0 }}>
        {items.map((item, index) => (
          <div key={item.icon} role="none">
            {index > 0 && index === items.length - 1 && <hr />}
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                // The keyboard goes back where it was before anything else moves it.
                layer.current!.hidePopover();
                item.run();
              }}
            >
              <Icon name={item.icon} size={16} filled={item.filled ?? false} />
              <span className="grow">{item.label}</span>
              {item.key && <span className="muted">{item.key}</span>}
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
