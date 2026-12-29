import { type RefObject, useLayoutEffect, useRef, useState } from 'react';
import { t } from '../text.ts';

interface Props {
  video: RefObject<HTMLVideoElement | null>;
  src: string;
  /** Width over height, as shown. */
  shape: number;
  onClick: () => void;
}

/** The video, as large as it can be without cutting anything. */
export function Stage({ video, src, shape, onClick }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [area, setArea] = useState({ width: 0, height: 0 });
  const [failed, setFailed] = useState(false);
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

  return (
    <div className="stage" ref={ref}>
      <div className="picture" style={{ left, top, width, height }}>
        <video ref={video} src={src} preload="auto" onClick={onClick} onError={() => setFailed(true)} />
      </div>
      {failed && (
        <div className="message" role="alert">
          <p>{t.cannotPlay}</p>
        </div>
      )}
    </div>
  );
}
