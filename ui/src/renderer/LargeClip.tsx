import type { Clip } from '../shared/types.ts';
import { clock, duration, size } from './format.ts';
import { Icon } from './Icon.tsx';
import { openClip } from './open.ts';
import { Star } from './Star.tsx';
import { appName, t } from './text.ts';
import { Thumbnail } from './Thumbnail.tsx';

/** A clip in large, with what to know about it and what to do with it. As wide as its parent when
 * no width is given. */
export function LargeClip({ clip, width }: { clip: Clip; width?: number }) {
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
            {clip.missing ? t.missing : `${duration(clip.duration)}, ${size(clip.size)}`}
          </div>
        </div>
        <Star clip={clip} />
        <button type="button" className="button primary" disabled={clip.missing} onClick={() => openClip(clip)}>
          <Icon name="scissors" size={16} />
          {t.trim}
        </button>
      </div>
    </div>
  );
}
