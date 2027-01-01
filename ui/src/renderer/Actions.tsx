import type { Clip } from '../shared/types.ts';
import { DeleteButton } from './Delete.tsx';
import { exact } from './format.ts';
import { Icon } from './Icon.tsx';
import { openClip } from './open.ts';
import { Star } from './Star.tsx';
import { t } from './text.ts';

export const lengthOf = (clip: Clip) => (clip.adjusted ? exact(clip.duration) : t.recorded(clip.duration));

/** What to do with a clip: the same, in the same order, wherever one is shown. `primary`: the only
 * clip that the screen is about. */
export function Actions({ clip, primary = false }: { clip: Clip; primary?: boolean }) {
  return (
    <div className="actions">
      <button
        type="button"
        className={primary && !clip.adjusted ? 'button primary adjust' : 'button secondary adjust'}
        title={t.adjust}
        disabled={clip.missing}
        onClick={() => openClip(clip)}
      >
        <Icon name="scissors" size={16} />
        <span>{t.adjust}</span>
      </button>
      <Star clip={clip} />
      <DeleteButton clip={clip} />
    </div>
  );
}

/** The same next to a small picture, where they only show under the mouse, and the star on a favorite. */
export function SmallActions({ clip, adjust = false }: { clip: Clip; adjust?: boolean }) {
  return (
    <div className="small-actions">
      {adjust && (
        <button type="button" className="small-action" aria-label={t.adjust} title={t.adjust} disabled={clip.missing} onClick={() => openClip(clip)}>
          <Icon name="scissors" size={16} />
        </button>
      )}
      <Star clip={clip} small />
      <DeleteButton clip={clip} small />
    </div>
  );
}
