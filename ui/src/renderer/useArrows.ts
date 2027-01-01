import { type RefObject, useEffect } from 'react';
import { pickBetween } from './pick.ts';

/** The arrows go from a clip to the one next to it, or to the closest one above or below. */
export function useArrows(ref: RefObject<HTMLElement | null>): void {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
      if (!way || event.target instanceof HTMLSelectElement) return;
      event.preventDefault();
      const clips = [...ref.current!.querySelectorAll<HTMLElement>('[data-clip]:not(:disabled)')];
      const current = clips.find((clip) => clip === document.activeElement);
      // The first press lands on the clip that was just saved.
      if (!current) return ref.current!.querySelector<HTMLElement>('.slice.latest [data-clip]')?.focus();
      const from = current.getBoundingClientRect();
      const [dx, dy] = way as [number, number];
      let best: HTMLElement | undefined;
      let shortest = Infinity;
      for (const clip of clips) {
        const to = clip.getBoundingClientRect();
        const [right, down] = [to.left - from.left, to.top - from.top];
        const sameLine = Math.abs(down) < 8;
        if (dx !== 0 ? !sameLine || right * dx <= 0 : sameLine || down * dy <= 0) continue;
        const distance = dx !== 0 ? Math.abs(right) : Math.abs(down) * 100 + Math.abs(right);
        if (distance < shortest) [best, shortest] = [clip, distance];
      }
      if (!best) return;
      if (event.shiftKey) pickBetween(Number(current.dataset.clip), Number(best.dataset.clip));
      best.focus();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [ref]);
}
