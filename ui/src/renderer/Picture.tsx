import { useCallback, useEffect, useState } from 'react';

/** Small files: coming back to a screen shows its pictures at once. */
const KEPT = 240;
const kept = new Map<string, HTMLImageElement>();

/** Loads a picture before it is needed, and keeps it. */
export function preload(src: string): HTMLImageElement {
  const known = kept.get(src);
  const picture = known ?? new Image();
  if (!known) {
    picture.src = src;
    // Not there yet: it may be next time.
    picture.onerror = () => kept.delete(src);
  }
  // The most recent ones last.
  kept.delete(src);
  kept.set(src, picture);
  if (kept.size > KEPT) kept.delete(kept.keys().next().value!);
  return picture;
}

/** A picture that is there from the start when it is known, fades in when it is not, and stays until
 * the next one can replace it. */
export function Picture({ src }: { src: string }) {
  const [shown, setShown] = useState(src);
  useEffect(() => {
    if (src === shown) return;
    let late = false;
    const show = () => {
      if (!late) setShown(src);
    };
    preload(src).decode().then(show, show);
    return () => {
      late = true;
    };
  }, [src, shown]);
  const mount = useCallback((element: HTMLImageElement | null) => {
    if (!element) return;
    if (element.complete) element.decoding = 'sync';
    else element.dataset.arriving = '';
  }, []);
  useEffect(() => void preload(shown), [shown]);
  const arrived = (element: HTMLImageElement) => delete element.dataset.arriving;
  return (
    <img
      ref={mount}
      src={shown}
      alt=""
      draggable={false}
      decoding="async"
      onLoad={(event) => arrived(event.currentTarget)}
      onError={(event) => arrived(event.currentTarget)}
    />
  );
}
