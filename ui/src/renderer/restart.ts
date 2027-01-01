import { useEffect, useState } from 'react';
import { useStore } from './store.ts';

/** Past this, it did not start: the button can be pressed again. */
const START_MS = 8000;

/** Starts the engine again, and whether it is on its way. The connection notices it by itself. */
export function useRestart(): [boolean, () => void] {
  const [starting, setStarting] = useState(false);
  const connected = useStore((s) => s.connected);
  useEffect(() => {
    if (!starting) return;
    const timer = window.setTimeout(() => setStarting(false), START_MS);
    return () => clearTimeout(timer);
  }, [starting]);
  useEffect(() => setStarting(false), [connected]);
  const start = () => {
    window.rollback.startEngine();
    setStarting(true);
  };
  return [starting, start];
}
