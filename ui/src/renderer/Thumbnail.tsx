import { type MouseEvent, useEffect, useMemo, useRef, useState } from 'react';
import { type Clip, CURVE, STRIP_PICTURES } from '../shared/types.ts';
import { exact } from './format.ts';
import { openClip } from './open.ts';
import { Curve } from './recut/curve.ts';

/** Passing over a clip, or a click on it, must not start anything. */
const HOVER_MS = 200;
/** Once the mouse stops, the video goes on from there. */
const REST_MS = 250;
/** The end of the clip is what the player wanted to save. */
const PREVIEW_SECONDS = 12;

interface Props {
  clip: Clip;
  /** The keyboard is on it. */
  focused?: boolean;
  /** Shown large: takes the poster instead of the thumbnail. */
  large?: boolean;
  /** The mouse goes through the clip, and a click opens it where the mouse is. */
  browsable?: boolean;
}

/** The still picture of a clip. From left to right, the mouse goes through it like on the timeline
 * of the re-cut screen, which finds a moment without opening anything. The picture fills its
 * parent, which may be narrower: it is cut on its sides, never squeezed. */
export function Thumbnail({ clip, focused = false, large = false, browsable = false }: Props) {
  const curve = useMemo(() => new Curve(clip.duration, CURVE), [clip.duration]);
  /** Where the mouse is, from 0 to 1. */
  const [place, setPlace] = useState<number | null>(null);
  const [start, setStart] = useState<number | null>(null);
  const entered = useRef(0);
  const [first, last] = clip.moment ?? [0, clip.duration];
  // The moment that was kept is short: each second gets the same room.
  const timeAt = (at: number) => (clip.moment ? first + at * (last - first) : curve.time(at));
  const time = place === null ? null : timeAt(place);

  useEffect(() => {
    setStart(null);
    if (clip.missing || (place === null && !focused)) return;
    const from = time ?? (clip.moment ? first : Math.max(0, last - PREVIEW_SECONDS));
    const timer = setTimeout(() => setStart(from), REST_MS);
    return () => clearTimeout(timer);
  }, [time, focused, clip.missing, first, last]);

  const move = (event: MouseEvent<HTMLElement>) => {
    if (event.timeStamp - entered.current < HOVER_MS) return;
    const area = event.currentTarget.getBoundingClientRect();
    setPlace(Math.min(1, Math.max(0, (event.clientX - area.left) / area.width)));
  };
  const mouse = browsable &&
    !clip.missing && {
      onMouseEnter: (event: MouseEvent) => (entered.current = event.timeStamp),
      onMouseMove: move,
      onMouseLeave: () => setPlace(null),
      onClick: (event: MouseEvent) => {
        if (time === null) return;
        event.stopPropagation();
        openClip(clip, time);
      },
    };
  const picture = time === null ? 0 : Math.min(STRIP_PICTURES - 1, Math.floor(curve.position(time) * STRIP_PICTURES));
  return (
    <span className="thumbnail" {...mouse}>
      <span className="thumbnail-picture">
        {clip.thumbnail && (
          <img
            src={`/preview/${clip.id}/${large ? clip.thumbnail.replace('thumbnail', 'poster') : clip.thumbnail}`}
            alt=""
            draggable={false}
            decoding="async"
          />
        )}
        {place !== null && (
          <span
            className="moment"
            style={{
              backgroundImage: `url(/preview/${clip.id}/strip.jpg)`,
              backgroundSize: `${STRIP_PICTURES * 100}% 100%`,
              backgroundPositionX: `${(picture / (STRIP_PICTURES - 1)) * 100}%`,
            }}
          />
        )}
        {start !== null && <Preview key={start} clip={clip} start={start} end={last} />}
      </span>
      {time !== null && place !== null && (
        <>
          <span className="moment-line" style={{ left: `${place * 100}%` }} />
          <span className="moment-time">{clip.moment ? exact(time - first) : `-${exact(last - time)}`}</span>
        </>
      )}
    </span>
  );
}

function Preview({ clip, start, end }: { clip: Clip; start: number; end: number }) {
  const ref = useRef<HTMLVideoElement>(null);
  const [shown, setShown] = useState(false);
  useEffect(() => {
    const video = ref.current!;
    const stop = () => video.pause();
    video.currentTime = start;
    void video.play().catch(() => {});
    window.addEventListener('blur', stop);
    return () => {
      window.removeEventListener('blur', stop);
      // Without this, the decoder and its memory stay until the next cleanup of the page.
      video.removeAttribute('src');
      video.load();
    };
  }, [start]);
  return (
    <video
      ref={ref}
      src={`/clip/${clip.id}`}
      muted
      onPlaying={() => setShown(true)}
      onEnded={(event) => {
        event.currentTarget.currentTime = start;
        void event.currentTarget.play().catch(() => {});
      }}
      onTimeUpdate={(event) => {
        if (event.currentTarget.currentTime >= end) event.currentTarget.currentTime = start;
      }}
      style={{ opacity: shown ? 1 : 0, objectFit: clip.width / clip.height < (16 / 9) * 0.98 ? 'fill' : 'cover' }}
    />
  );
}
