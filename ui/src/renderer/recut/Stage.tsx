import { type ReactNode, type RefObject, useLayoutEffect, useRef, useState } from 'react';
import { t } from '../text.ts';

interface Props {
  /** Once it is open: the right click is about it. */
  clip?: number;
  /** With `src`, once the clip is open. */
  video?: RefObject<HTMLVideoElement | null>;
  src?: string;
  /** Width over height, as shown. */
  shape: number;
  /** Shown until the video has its picture. */
  still: ReactNode;
  problem?: string | null;
  onClick?: () => void;
}

/** The video, as large as it can be without cutting anything. */
export function Stage({ clip, video, src, shape, still, problem, onClick }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [area, setArea] = useState({ width: 0, height: 0 });
  const [failed, setFailed] = useState(false);
  const [drawn, setDrawn] = useState(false);
  useLayoutEffect(() => {
    const element = ref.current!;
    const measure = () => setArea({ width: element.clientWidth, height: element.clientHeight });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const height = Math.floor(Math.min(area.height, area.width / shape));
  const width = Math.floor(height * shape);
  const left = Math.floor((area.width - width) / 2);
  const top = Math.floor((area.height - height) / 2);
  const message = failed ? t.cannotPlay : problem;
  // It loads its very first picture before it goes to the one asked for.
  const onPicture = () => {
    const element = video?.current;
    if (!drawn && element && !element.seeking && element.readyState >= 2) setDrawn(true);
  };

  return (
    <div className="stage" ref={ref} data-menu={clip}>
      <div className="picture" style={{ left, top, width, height }}>
        {!message && still}
        {video && (
          <video
            ref={video}
            src={src}
            preload="auto"
            style={{ opacity: drawn ? 1 : 0 }}
            onClick={onClick}
            onLoadedData={onPicture}
            onSeeked={onPicture}
            onError={() => setFailed(true)}
          />
        )}
      </div>
      {message && (
        <div className="message" role="alert">
          <p>{message}</p>
        </div>
      )}
    </div>
  );
}
