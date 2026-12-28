import { useEffect, useRef, useState } from 'react';
import type { Clip } from '../shared/types.ts';

/** Passing over a clip must not start its video. */
const HOVER_MS = 200;
/** The end of the clip is what the player wanted to save. */
const PREVIEW_SECONDS = 12;

interface Props {
  clip: Clip;
  playing: boolean;
  /** Shown large: takes the poster instead of the thumbnail. */
  large?: boolean;
}

/** The still picture of a clip, and its video while the mouse is on it. It fills its parent,
 * which may be narrower: the picture is cut on its sides, never squeezed. */
export function Thumbnail({ clip, playing, large = false }: Props) {
  const [video, setVideo] = useState(false);
  useEffect(() => {
    if (!playing || clip.missing) return;
    const timer = setTimeout(() => setVideo(true), HOVER_MS);
    return () => {
      clearTimeout(timer);
      setVideo(false);
    };
  }, [playing, clip.missing]);
  return (
    <span className="thumbnail">
      <span className="thumbnail-picture">
        {clip.thumbnail && (
          <img
            src={`/preview/${clip.id}/${large ? 'poster' : 'thumbnail'}.jpg`}
            alt=""
            draggable={false}
            decoding="async"
          />
        )}
        {video && <Preview clip={clip} />}
      </span>
    </span>
  );
}

function Preview({ clip }: { clip: Clip }) {
  const ref = useRef<HTMLVideoElement>(null);
  const [shown, setShown] = useState(false);
  const start = Math.max(0, clip.duration - PREVIEW_SECONDS);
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
      style={{ opacity: shown ? 1 : 0, objectFit: clip.width / clip.height < (16 / 9) * 0.98 ? 'fill' : 'cover' }}
    />
  );
}
