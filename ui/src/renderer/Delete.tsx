import type { Clip } from '../shared/types.ts';
import { askToDelete, cancelDelete, confirmDelete } from './remove.ts';
import { Dialog } from './Dialog.tsx';
import { Icon } from './Icon.tsx';
import { clearPicked, pick, pickAll, useIsPicked } from './pick.ts';
import { size } from './format.ts';
import { toggleFavorite } from './Star.tsx';
import { useStore } from './store.ts';
import { t } from './text.ts';

export function DeleteButton({ clip, small = false }: { clip: Clip; small?: boolean }) {
  return (
    <button
      type="button"
      className={small ? 'small-action' : 'button secondary square'}
      aria-label={t.delete}
      title={t.deleteHelp}
      disabled={clip.missing}
      onClick={() => askToDelete([clip])}
    >
      <Icon name="trash-2" size={small ? 16 : 18} />
    </button>
  );
}

/** In the corner of a picture, where it only shows under the mouse or once something is picked. */
export function Check({ clip }: { clip: Clip }) {
  const picked = useIsPicked(clip.id);
  if (clip.missing) return null;
  return (
    <button
      type="button"
      className="check"
      role="checkbox"
      aria-checked={picked}
      aria-label={t.pick}
      title={t.pickHelp}
      onClick={(event) => pick(clip, event.shiftKey)}
    >
      <span>{picked && <Icon name="check" size={14} />}</span>
    </button>
  );
}

/** Takes the place of the title and the filters while clips are picked. */
export function PickedBar({ clips }: { clips: Clip[] }) {
  const picked = useStore((s) => s.picked);
  const chosen = clips.filter((clip) => picked.has(clip.id));
  return (
    <header className="page-header">
      <div className="heading">
        <h1>{t.picked(chosen.length)}</h1>
        <span className="muted">{size(chosen.reduce((sum, clip) => sum + clip.size, 0))}</span>
      </div>
      <button
        type="button"
        className="button ghost"
        disabled={clips.every((clip) => clip.missing || picked.has(clip.id))}
        onClick={pickAll}
      >
        {t.pickAll}
      </button>
      <button type="button" className="button ghost" onClick={clearPicked}>
        {t.pickNone}
      </button>
      <button
        type="button"
        className="button secondary"
        aria-pressed={chosen.every((clip) => clip.favorite)}
        title={t.favoriteHelp}
        onClick={() => toggleFavorite(...chosen)}
      >
        <Icon name="star" size={16} filled={chosen.every((clip) => clip.favorite)} />
        {t.favorite}
      </button>
      <button type="button" className="button secondary" title={t.deleteHelp} onClick={() => askToDelete(chosen, clips)}>
        <Icon name="trash-2" size={16} />
        {t.delete}
      </button>
    </header>
  );
}

/** Before a favorite leaves. */
export function DeleteDialog() {
  const clips = useStore((s) => s.asking?.clips);
  if (!clips) return null;
  const favorites = clips.filter((clip) => clip.favorite).length;
  return (
    <Dialog title={t.deleteTitle(clips.length)} onCancel={cancelDelete}>
      <p>{t.deleteFavorites(favorites, clips.length)}</p>
      <div className="dialog-buttons">
        <button type="button" className="button ghost" onClick={cancelDelete}>
          {t.cancel}
        </button>
        <button type="button" className="button destructive" onClick={confirmDelete}>
          {t.delete}
        </button>
      </div>
    </Dialog>
  );
}
