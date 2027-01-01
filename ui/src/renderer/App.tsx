import { type ComponentType, useEffect, useLayoutEffect, useState } from 'react';
import { ClipMenu } from './ClipMenu.tsx';
import { DeleteDialog } from './Delete.tsx';
import { tellUnseen } from './Export.tsx';
import { Gallery } from './Gallery.tsx';
import { Notices } from './Notice.tsx';
import { useRestart } from './restart.ts';
import { SettingsScreen } from './Settings.tsx';
import { call, getState, on, reload, setState, useStore } from './store.ts';
import { t } from './text.ts';
import { TopBar } from './TopBar.tsx';

/** The gallery is all that the first picture needs: the rest is loaded right after. */
const loadRecut = () => import('./recut/Recut.tsx');

/** Past this, the window is shown as it is: pictures that come late fade in. */
const PICTURES_MS = 250;

/** The letters and the pictures of the first screen are there. */
async function complete(): Promise<void> {
  const pictures = [...document.images].map((picture) => picture.decode().catch(() => {}));
  await Promise.race([
    Promise.all([document.fonts.ready, ...pictures]),
    new Promise((resolve) => setTimeout(resolve, PICTURES_MS)),
  ]);
}

// The first movement waits for eyes to see it.
document.documentElement.dataset.hidden = '';
on('shown', () => {
  delete document.documentElement.dataset.hidden;
  performance.mark('shown');
});

export function App() {
  const ready = useStore((s) => s.snapshot !== null);
  const lost = useStore((s) => s.lost);
  const open = useStore((s) => s.ui.open?.id ?? null);
  const screen = useStore((s) => s.ui.screen);
  const [Recut, setRecut] = useState<ComponentType<{ id: number }> | null>(null);

  // The window comes with everything in it, never piece by piece.
  useLayoutEffect(() => {
    if (!ready && !lost) return;
    const loaded = loadRecut().then((module) => setRecut(() => module.Recut));
    const first = getState().ui.open ? loaded : Promise.resolve();
    void first.then(() => requestAnimationFrame(() => void complete().then(() => window.rollback.ready())));
  }, [ready, lost]);
  useEffect(() => tellUnseen(getState().snapshot?.export), [ready]);
  const moved = useStore((s) => s.snapshot?.move?.over === true);
  useEffect(() => {
    if (moved) tellMoved();
  }, [moved]);

  return (
    <>
      {ready && open !== null ? (
        Recut ? <Recut key={open} id={open} /> : <div className="recut" />
      ) : (
        <div className="shell">
          <TopBar />
          {lost && !ready ? <NoEngine /> : screen === 'settings' && ready ? <SettingsScreen /> : <Gallery />}
        </div>
      )}
      <Notices />
      <DeleteDialog />
      <ClipMenu />
    </>
  );
}

/** The clips are in their new folder. What stayed behind is said where the folder is chosen. */
function tellMoved(): void {
  const { snapshot, ui } = getState();
  const move = snapshot?.move;
  const partly = move?.stopped || (move?.failed ?? 0) > 0;
  if (!move || (partly && ui.screen === 'settings' && !ui.open)) return;
  const title = move.stopped ? t.moveStopped : t.moved(move.done, move.failed);
  setState({ news: { title, text: snapshot.folder.path, folder: () => window.rollback.showFolder() } });
  // The settings show the folder again.
  void call('move.acknowledge').then(() => reload(), () => {});
}

function NoEngine() {
  const [starting, start] = useRestart();
  return (
    <div className="content">
      <main className="message" role="alert">
        <p>{t.noEngine}</p>
        <button type="button" className="button primary" disabled={starting} onClick={start}>
          {starting ? t.startingEngine : t.startEngine}
        </button>
      </main>
    </div>
  );
}
