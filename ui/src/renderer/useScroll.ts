import { type RefObject, useLayoutEffect, useRef, useState } from 'react';
import { getState, go } from './store.ts';

export interface Viewport {
  top: number;
  width: number;
  height: number;
}

/** Drawn beyond each edge, so that fast scrolling shows no hole. */
export const MARGIN = 320;

/** Follows a scrolling area, finds its position again, and remembers it. */
export function useScroll(): [RefObject<HTMLDivElement | null>, Viewport] {
  const ref = useRef<HTMLDivElement>(null);
  const [viewport, setViewport] = useState<Viewport>({ top: 0, width: 0, height: 0 });
  useLayoutEffect(() => {
    const element = ref.current!;
    const measure = () =>
      setViewport({ top: element.scrollTop, width: element.clientWidth, height: element.clientHeight });
    let timer = 0;
    const onScroll = () => {
      measure();
      clearTimeout(timer);
      timer = window.setTimeout(() => go({ scroll: element.scrollTop }), 200);
    };
    element.scrollTop = getState().ui.scroll;
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    element.addEventListener('scroll', onScroll, { passive: true });
    return () => {
      clearTimeout(timer);
      observer.disconnect();
      element.removeEventListener('scroll', onScroll);
    };
  }, []);
  return [ref, viewport];
}
