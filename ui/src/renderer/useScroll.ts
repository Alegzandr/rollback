import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Day } from './days.ts';
import { getState, go } from './store.ts';

/** What both views of the gallery take. */
export interface Shown {
  days: Day[];
  /** Says which day is on top. */
  onDay: (day: Day) => void;
  /** The day to go to. */
  jump: Day | null;
}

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
  // The content is as high as it was only once it knows its width.
  const sized = viewport.width > 0;
  useLayoutEffect(() => {
    const element = ref.current!;
    if (!sized || element.scrollTop === getState().ui.scroll) return;
    element.scrollTop = getState().ui.scroll;
    setViewport((known) => ({ ...known, top: element.scrollTop }));
  }, [sized]);
  return [ref, viewport];
}

/** Goes to the day of `jump`, and returns it until the user scrolls: the last days have too little
 * under them to come on top. */
export function useJump(
  ref: RefObject<HTMLElement | null>,
  viewport: Viewport,
  { days, jump }: Shown,
  positionOf: (day: Day) => number,
): Day | undefined {
  // The view that was left has already answered this one.
  const answered = useRef(jump);
  const [landing, setLanding] = useState<{ day: Day; top: number } | null>(null);
  useEffect(() => {
    if (!jump || jump === answered.current) return;
    answered.current = jump;
    ref.current!.scrollTop = positionOf(jump);
    setLanding({ day: jump, top: ref.current!.scrollTop });
  });
  return landing?.top === viewport.top ? days.find((day) => day.time === landing.day.time) : undefined;
}
