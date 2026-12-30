import type { Clip } from '../shared/types.ts';
import { clock, exact, size } from './format.ts';
import { Export } from './Export.tsx';
import { Icon } from './Icon.tsx';
import { openClip } from './open.ts';
import { Selfcut } from './Selfcut.tsx';
import { Star } from './Star.tsx';
import { appName, t } from './text.ts';
import { Thumbnail } from './Thumbnail.tsx';

/** A clip in large, with what to know about it and what to do with it. As wide as its parent when
 * no width is given. */
export function LargeClip({ clip, width }: { clip: Clip; width?: number }) {
  const length = clip.adjusted ? exact(clip.duration) : t.recorded(clip.duration);
  const [app, time] = [appName(clip.app), clock(clip.takenAt)];
  return (
    <div className={clip.missing ? 'large missing' : 'large'} style={{ width }}>
      <button
        type="button"
        className="large-picture"
        data-clip={clip.id}
        aria-label={t.clipName(app, time)}
        disabled={clip.missing}
        onClick={() => openClip(clip)}
      >
        <Thumbnail clip={clip} large browsable />
      </button>
      <div className="large-text">
        <div className="key-figure">{time}</div>
        <div className="grow">
          <h2 className="ellipsis">{app}</h2>
          <div className="muted ellipsis">
            {clip.missing ? t.missing : `${length}, ${size(clip.size)}`}
          </div>
        </div>
        <Star clip={clip} />
        <button type="button" className={clip.adjusted ? 'button secondary' : 'button primary'} disabled={clip.missing} onClick={() => openClip(clip)}>
          <Icon name="scissors" size={16} />
          {t.adjust}
        </button>
      </div>
      {/* No room in the reel: opening the clip offers it. */}
      {clip.adjusted && width === undefined && (
        <div className="outcomes">
          <Export id={clip.id} disabled={clip.missing} />
          <Selfcut id={clip.id} disabled={clip.missing} />
        </div>
      )}
    </div>
  );
}
