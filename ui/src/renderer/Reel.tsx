import { type CSSProperties, useRef, useState } from 'react';
import type { Clip } from '../shared/types.ts';
import type { Day } from './days.ts';
import { Actions } from './Actions.tsx';
import { Check } from './Delete.tsx';
import { clock, lengthOf, size } from './format.ts';
import { Icon } from './Icon.tsx';
import { isMorphing } from './motion.ts';
import { clickClip, useIsPicked } from './pick.ts';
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
const LATEST = 320;
/** What a clip needs for its buttons to show: see `.actions` in styles.css. */
const ACTIONS = 244;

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
  // From the oldest to the last one.
  const clips = day.clips.slice(0, count).toReversed();
  const latest = clips.at(-1)!;
  const slices = clips.length - 1;
  const room = width - whole - slices * STEP;
  const slice = Math.min(whole, room / Math.max(1, slices));
  const opened = Math.max(slice, ACTIONS, Math.min(whole * OPENED, slice + whole - LATEST));
  const isSliceOpen = over !== null && over !== latest.id && clips.some((clip) => clip.id === over);
  // Coming back from a clip, its picture already moves to its place.
  const [enters] = useState(() => !isMorphing());
  // A clip that was just saved pushes the one before, which narrows to its slice.
  const first = useRef(latest.takenAt);
  const pushed = latest.takenAt > first.current ? clips.at(-2)?.id : null;
  const widthOf = (clip: Clip) => {
    if (clip === latest) return isSliceOpen ? whole - (opened - slice) : whole;
    return clip.id === over ? opened : slice;
  };
  return (
    <section
      className={['reel', slices === 0 && 'alone', enters && 'enters'].filter(Boolean).join(' ')}
      style={{ '--reel': `${height}px`, '--whole': `${whole}px` } as CSSProperties}
    >
      {clips.map((clip) => (
        <Slice
          key={clip.id}
          clip={clip}
          latest={clip === latest}
          pushed={clip.id === pushed}
          width={widthOf(clip)}
          onOver={(now) => setOver(now ? clip.id : null)}
        />
      ))}
    </section>
  );
}

interface SliceProps {
  clip: Clip;
  width: number;
  latest: boolean;
  /** It was the last clip a moment ago. */
  pushed: boolean;
  onOver: (over: boolean) => void;
}

function Slice({ clip, width, latest, pushed, onOver }: SliceProps) {
  const [focused, setFocused] = useState(false);
  const focus = (now: boolean) => {
    setFocused(now);
    onOver(now);
  };
  const picked = useIsPicked(clip.id);
  const [app, time] = [appName(clip.app), clock(clip.takenAt)];
  return (
    <div
      className={['slice', clip.missing && 'missing', picked && 'picked', latest && 'latest', pushed && 'pushed'].filter(Boolean).join(' ')}
      style={{ width }}
      data-menu={clip.id}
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
        aria-disabled={clip.missing}
        onClick={(event) => clickClip(clip, event)}
      >
        <Thumbnail clip={clip} focused={focused} large browsable />
      </button>
      <Check clip={clip} />
      <div className="slice-text">
        <div className="grow">
          <div className="name">
            {time}
            {clip.favorite && <Icon name="star" size={12} filled />}
          </div>
          <div className="muted ellipsis">
            {clip.missing ? t.missing : app}
            {!clip.missing && <span className="details">{`, ${lengthOf(clip)}, ${size(clip.size)}`}</span>}
          </div>
        </div>
        <Actions clip={clip} />
      </div>
    </div>
  );
}
