import type { Clip } from '../shared/types.ts';
import { Actions } from './Actions.tsx';
import { clock, lengthOf, size } from './format.ts';
import { Export } from './Export.tsx';
import { clickClip } from './pick.ts';
import { Selfcut } from './Selfcut.tsx';
import { appName, t } from './text.ts';
import { Thumbnail } from './Thumbnail.tsx';

/** A clip in large, with what to know about it and what to do with it. */
export function LargeClip({ clip }: { clip: Clip }) {
  const [app, time] = [appName(clip.app), clock(clip.takenAt)];
  return (
    <div className={clip.missing ? 'large missing' : 'large'} data-menu={clip.id}>
      <button
        type="button"
        className="large-picture"
        data-clip={clip.id}
        aria-label={t.clipName(app, time)}
        aria-disabled={clip.missing}
        onClick={(event) => clickClip(clip, event)}
      >
        <Thumbnail clip={clip} large browsable />
      </button>
      <div className="large-text">
        <div className="key-figure">{time}</div>
        <div className="grow">
          <h2 className="ellipsis">{app}</h2>
          <div className="muted ellipsis">
            {clip.missing ? t.missing : `${lengthOf(clip)}, ${size(clip.size)}`}
          </div>
        </div>
        <Actions clip={clip} primary />
      </div>
      {clip.adjusted && (
        <div className="outcomes">
          <Export id={clip.id} disabled={clip.missing} />
          <Selfcut id={clip.id} disabled={clip.missing} />
        </div>
      )}
    </div>
  );
}
