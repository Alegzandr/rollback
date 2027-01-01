import { type MouseEvent, useEffect, useMemo, useRef, useState } from 'react';
import { type Clip, CURVE, STRIP_PICTURES } from '../shared/types.ts';
import { exact } from './format.ts';
import { clickClip } from './pick.ts';
import { Picture, preload } from './Picture.tsx';
import { isNarrow } from './shape.ts';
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
  const time = place === null ? null : curve.time(place);

  useEffect(() => {
    setStart(null);
    if (clip.missing || (place === null && !focused)) return;
    const from = time ?? (clip.adjusted ? 0 : Math.max(0, clip.duration - PREVIEW_SECONDS));
    const timer = setTimeout(() => setStart(from), REST_MS);
    return () => clearTimeout(timer);
  }, [time, focused, clip.missing, clip.adjusted, clip.duration]);

  const move = (event: MouseEvent<HTMLElement>) => {
    if (event.timeStamp - entered.current < HOVER_MS) return;
    const area = event.currentTarget.getBoundingClientRect();
    setPlace(Math.min(1, Math.max(0, (event.clientX - area.left) / area.width)));
  };
  const mouse = browsable &&
    !clip.missing && {
      onMouseEnter: (event: MouseEvent) => {
        entered.current = event.timeStamp;
        // Here before the mouse starts going through it.
        preload(`/preview/${clip.preview}/strip.jpg`);
      },
      onMouseMove: move,
      onMouseLeave: () => setPlace(null),
      onClick: (event: MouseEvent) => {
        if (time === null) return;
        event.stopPropagation();
        clickClip(clip, event, time);
      },
    };
  return (
    <span className="thumbnail" {...mouse}>
      <span className="thumbnail-picture">
        {clip.thumbnail && <Picture src={`/preview/${clip.preview}/${large ? 'poster' : 'thumbnail'}.jpg`} />}
        {place !== null && <Moment clip={clip} place={place} />}
        {start !== null && <Preview key={`${clip.preview} ${start}`} clip={clip} start={start} />}
      </span>
      {time !== null && place !== null && (
        <>
          <span className="moment-line" style={{ left: `${place * 100}%` }} />
          <span className="moment-time">{clip.adjusted ? exact(time) : `-${exact(clip.duration - time)}`}</span>
        </>
      )}
    </span>
  );
}

/** The picture of the strip at a place, from 0 to 1. */
export function Moment({ clip, place }: { clip: Clip; place: number }) {
  const picture = Math.min(STRIP_PICTURES - 1, Math.floor(place * STRIP_PICTURES));
  return (
    <span
      className="moment"
      style={{
        backgroundImage: `url(/preview/${clip.preview}/strip.jpg)`,
        backgroundSize: `${STRIP_PICTURES * 100}% 100%`,
        backgroundPositionX: `${(picture / (STRIP_PICTURES - 1)) * 100}%`,
      }}
    />
  );
}

function Preview({ clip, start }: { clip: Clip; start: number }) {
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
      src={`/clip/${clip.id}?${clip.preview}`}
      muted
      onPlaying={() => setShown(true)}
      onEnded={(event) => {
        event.currentTarget.currentTime = start;
        void event.currentTarget.play().catch(() => {});
      }}
      style={{ opacity: shown ? 1 : 0, objectFit: isNarrow(clip) ? 'fill' : 'cover' }}
    />
  );
}
