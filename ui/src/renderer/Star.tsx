import type { Clip } from '../shared/types.ts';
import { Icon } from './Icon.tsx';
import { pop } from './motion.ts';
import { setFavorite } from './store.ts';
import { t } from './text.ts';

export function toggleFavorite(clip: Clip): void {
  setFavorite(clip.id, !clip.favorite);
}

/** `small`: next to the name of a clip, where it only shows on a favorite or under the mouse. */
export function Star({ clip, small = false }: { clip: Clip; small?: boolean }) {
  return (
    <button
      type="button"
      className={small ? 'small-star' : 'button secondary square'}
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
