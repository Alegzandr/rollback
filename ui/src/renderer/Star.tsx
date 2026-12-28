import type { Clip } from '../shared/types.ts';
import { Icon } from './Icon.tsx';
import { call } from './store.ts';
import { t } from './text.ts';

export function toggleFavorite(clip: Clip): void {
  void call('clip.favorite', { id: clip.id, favorite: !clip.favorite }).catch(() => {});
}

export function Star({ clip }: { clip: Clip }) {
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
