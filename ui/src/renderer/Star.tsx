import type { Clip } from '../shared/types.ts';
import { type Act, did } from './history.ts';
import { Icon } from './Icon.tsx';
import { pop } from './motion.ts';
import { getState, setFavorite } from './store.ts';
import { t } from './text.ts';

/** Several clips all become favorites, unless they all are already. */
export function toggleFavorite(...clips: Clip[]): void {
  const favorite = !clips.every((clip) => clip.favorite);
  const ids = clips.filter((clip) => clip.favorite !== favorite).map((clip) => clip.id);
  const added = { title: t.favorited(ids.length), text: t.favoritedHelp };
  const removed = { title: t.unfavorited(ids.length), text: t.unfavoritedHelp };
  const act: Act = {
    done: favorite ? added : removed,
    undone: favorite ? { ...removed, title: t.favoriteUndone } : { ...added, title: t.unfavoriteUndone },
    undo: async () => setFavorite(ids, !favorite),
    redo: async () => setFavorite(ids, favorite),
    clips: ids,
  };
  act.redo();
  // The star of a single clip says it all, unless it leaves the favorites on the screen.
  const { ui } = getState();
  const leaves = !favorite && ui.favorites && ui.screen === 'gallery' && !ui.open;
  did(act, clips.length === 1 && !leaves);
}

/** `small`: next to the name of a clip, where it only shows on a favorite or under the mouse. */
export function Star({ clip, small = false }: { clip: Clip; small?: boolean }) {
  return (
    <button
      type="button"
      className={small ? 'small-action' : 'button secondary square'}
      aria-pressed={clip.favorite}
      aria-label={t.favorite}
      title={t.favoriteHelp}
      onClick={(event) => {
        if (!clip.favorite) pop(event.currentTarget.firstElementChild);
        toggleFavorite(clip);
      }}
    >
      <Icon name="star" size={small ? 16 : 18} filled={clip.favorite} />
    </button>
  );
}
