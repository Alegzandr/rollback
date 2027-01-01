import { type CSSProperties, useRef, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import type { Day } from './days.ts';
import { clock } from './format.ts';
import { LargeClip } from './LargeClip.tsx';
import { isMorphing } from './motion.ts';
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

export interface ReelShape {
  /** Of the pictures. */
  height: number;
  /** Width of the last clip, whole. */
  whole: number;
  /** How many clips of the day fit, the last one included. */
  count: number;
}

export function reelShape(day: Day, width: number, windowHeight: number): ReelShape {
  const height = Math.round(Math.min(520, Math.max(256, windowHeight * 0.38), (width * 0.62) / WIDE));
  const whole = Math.round(height * WIDE);
  const count = Math.min(day.clips.length, 1 + Math.floor((width - whole) / (NARROWEST + STEP)));
  return { height, whole, count };
}

/** The clips of a day as a strip of film: the last one whole, at the end like the shortcut on the
 * timeline of the re-cut screen, and the ones before as slices that open under the mouse. */
export function Reel({ day, width, shape }: { day: Day; width: number; shape: ReelShape }) {
  const [over, setOver] = useState<number | null>(null);
  const { height, whole, count } = shape;
  const [latest, ...before] = day.clips.slice(0, count) as [Clip, ...Clip[]];
  const slices = before.toReversed();
  const alone = slices.length === 0;
  const room = width - whole - slices.length * STEP;
  const slice = Math.min(whole, room / Math.max(1, slices.length));
  const opened = Math.max(slice, Math.min(whole * OPENED, slice + whole - LATEST));
  // Coming back from a clip, its picture already moves to its place.
  const [enters] = useState(() => !isMorphing());
  // A clip that was just saved pushes the one before, which narrows to its slice.
  const first = useRef(latest.id);
  const pushed = latest.id === first.current ? null : slices.at(-1)?.id;
  return (
    <section className={['reel', alone && 'alone', enters && 'enters'].filter(Boolean).join(' ')} style={{ '--reel': `${height}px`, '--whole': `${whole}px` } as CSSProperties}>
      {slices.map((clip) => (
        <Slice
          key={clip.id}
          clip={clip}
          pushed={clip.id === pushed}
          width={clip.id === over ? opened : slice}
          onOver={(now) => setOver(now ? clip.id : null)}
        />
      ))}
      <LargeClip key={latest.id} clip={latest} width={alone ? width : over === null ? whole : whole - (opened - slice)} />
    </section>
  );
}

interface SliceProps {
  clip: Clip;
  width: number;
  /** It was the last clip a moment ago. */
  pushed: boolean;
  onOver: (over: boolean) => void;
}

function Slice({ clip, width, pushed, onOver }: SliceProps) {
  const [focused, setFocused] = useState(false);
  const focus = (now: boolean) => {
    setFocused(now);
    onOver(now);
  };
  const [app, time] = [appName(clip.app), clock(clip.takenAt)];
  return (
    <div
      className={['slice', clip.missing && 'missing', pushed && 'pushed'].filter(Boolean).join(' ')}
      style={{ width }}
      onMouseEnter={() => onOver(true)}
      onMouseLeave={() => onOver(false)}
      onFocus={() => focus(true)}
      onBlur={() => focus(false)}
    >
      <button
        type="button"
        className="clip-button"
        aria-label={t.clipName(app, time)}
        data-clip={clip.id}
        disabled={clip.missing}
        onClick={() => openClip(clip)}
      >
        <Thumbnail clip={clip} focused={focused} large browsable />
        <span className="slice-text">
          <span className="name">{time}</span>
          <span className="muted ellipsis">{clip.missing ? t.missing : app}</span>
        </span>
      </button>
      <Star clip={clip} small />
    </div>
  );
}
