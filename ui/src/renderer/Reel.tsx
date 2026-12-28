import { type CSSProperties, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import type { Day } from './days.ts';
import { clock, duration, size } from './format.ts';
import { Icon } from './Icon.tsx';
import { openClip } from './open.ts';
import { Star } from './Star.tsx';
import { appName, t } from './text.ts';
import { Thumbnail } from './Thumbnail.tsx';

const WIDE = 16 / 9;
/** The pictures fit into each other like the chevrons of the logo. Same value as in styles.css. */
const POINT = 14;
const GAP = 4;
const STEP = GAP - POINT;
/** Narrower than this, a picture says nothing: the oldest clips of the day leave the reel. */
const NARROWEST = 76;
/** How much of its shape a clip gets back under the mouse. */
const OPENED = 0.6;
/** The last clip keeps room for its name and its buttons. */
const LATEST = 400;

interface Props {
  day: Day;
  width: number;
  windowHeight: number;
}

/** The clips of a day as a strip of film: the last one whole, at the end like the shortcut on the
 * timeline of the re-cut screen, and the ones before as slices that open under the mouse. */
export function Reel({ day, width, windowHeight }: Props) {
  const [over, setOver] = useState<number | null>(null);
  const height = Math.round(Math.min(520, Math.max(256, windowHeight * 0.42), (width * 0.62) / WIDE));
  const whole = Math.round(height * WIDE);
  const [latest, ...before] = day.clips as [Clip, ...Clip[]];
  const slices = before.slice(0, Math.floor((width - whole) / (NARROWEST + STEP))).toReversed();
  const alone = slices.length === 0;
  const room = width - whole - slices.length * STEP;
  const slice = Math.min(whole, room / Math.max(1, slices.length));
  const opened = Math.max(slice, Math.min(whole * OPENED, slice + whole - LATEST));
  return (
    <section className={alone ? 'reel alone' : 'reel'} style={{ '--reel': `${height}px` } as CSSProperties}>
      {slices.map((clip) => (
        <Slice
          key={clip.id}
          clip={clip}
          width={clip.id === over ? opened : slice}
          onOver={(now) => setOver(now ? clip.id : null)}
        />
      ))}
      <Latest clip={latest} width={alone ? width : over === null ? whole : whole - (opened - slice)} />
    </section>
  );
}

function Slice({ clip, width, onOver }: { clip: Clip; width: number; onOver: (over: boolean) => void }) {
  const [over, setOver] = useState(false);
  const change = (now: boolean) => {
    setOver(now);
    onOver(now);
  };
  const [app, time] = [appName(clip.app), clock(clip.takenAt)];
  return (
    <button
      type="button"
      className={clip.missing ? 'slice missing' : 'slice'}
      style={{ width }}
      aria-label={t.clipName(app, time)}
      disabled={clip.missing}
      onClick={() => openClip(clip)}
      onMouseEnter={() => change(true)}
      onMouseLeave={() => change(false)}
      onFocus={() => change(true)}
      onBlur={() => change(false)}
    >
      <Thumbnail clip={clip} playing={over} large />
      <span className="slice-text">
        <b>
          {time}
          {clip.favorite && <Icon name="star" size={16} filled />}
        </b>
        <span className="muted ellipsis">{clip.missing ? t.missing : app}</span>
      </span>
    </button>
  );
}

function Latest({ clip, width }: { clip: Clip; width: number }) {
  const [over, setOver] = useState(false);
  const [app, time] = [appName(clip.app), clock(clip.takenAt)];
  return (
    <div className={clip.missing ? 'latest missing' : 'latest'} style={{ width }}>
      <button
        type="button"
        className="latest-picture"
        aria-label={t.clipName(app, time)}
        disabled={clip.missing}
        onClick={() => openClip(clip)}
        onMouseEnter={() => setOver(true)}
        onMouseLeave={() => setOver(false)}
      >
        <Thumbnail clip={clip} playing={over} large />
      </button>
      <div className="latest-text">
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
