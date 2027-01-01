import { type ComponentType, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { ClipMenu } from './ClipMenu.tsx';
import { DeleteDialog } from './Delete.tsx';
import { Export, ExportProgress, tellUnseen } from './Export.tsx';
import { Gallery } from './Gallery.tsx';
import { Icon } from './Icon.tsx';
import { settleDelete, undoDelete } from './remove.ts';
import { useRestart } from './restart.ts';
import { Selfcut } from './Selfcut.tsx';
import { SettingsScreen } from './Settings.tsx';
import { getState, on, setState, useStore } from './store.ts';
import { t } from './text.ts';
import { TopBar } from './TopBar.tsx';

const TOAST_MS = 4000;
/** With something to click. */
const OFFER_MS = 10_000;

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
      <ToastArea />
      <DeleteDialog />
      <ClipMenu />
    </>
  );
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

/** As long as a toast takes to leave, in styles.css. */
const LEAVE_MS = 120;

function ToastArea() {
  const toast = useStore((s) => s.toast);
  // The last one, still there while it leaves.
  const [shown, setShown] = useState(toast);
  if (toast && toast !== shown) setShown(toast);
  const area = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (toast) return;
    const timer = window.setTimeout(() => setShown(null), LEAVE_MS);
    return () => clearTimeout(timer);
  }, [toast]);
  useEffect(() => {
    // A failure stays until it is read.
    if (toast?.kind !== 'success') return;
    // Nor does one under the mouse, or whose menu is open.
    const hide = () => {
      if (area.current?.querySelector('.toast:hover, .toast :popover-open')) timer = window.setTimeout(hide, 1000);
      else setState({ toast: null });
    };
    let timer = window.setTimeout(hide, toast.kept === undefined && !toast.exported && !toast.deleted ? TOAST_MS : OFFER_MS);
    return () => clearTimeout(timer);
  }, [toast]);
  const deleted = toast?.deleted;
  useEffect(() => {
    if (!deleted) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() === 'z' && event.ctrlKey && !event.repeat) void undoDelete();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      settleDelete(deleted);
    };
  }, [deleted]);
  return (
    <div className="toast-area" role="status" ref={area}>
      <ExportProgress />
      {shown && (
        <div className={['toast', shown.kind, !toast && 'leaving'].filter(Boolean).join(' ')} inert={!toast}>
          <Icon name={ICONS[shown.kind]} />
          <div>
            <div className="strong">{shown.title}</div>
            {shown.text && <div className="muted">{shown.text}</div>}
            {shown.kept !== undefined && (
              <div className="outcomes">
                <Export id={shown.kept} />
                <Selfcut id={shown.kept} />
              </div>
            )}
            {shown.exported && (
              <div className="outcomes">
                <button type="button" className="button secondary" onClick={() => window.rollback.showExport()}>
                  <Icon name="folder-open" size={16} />
                  {t.showFile}
                </button>
              </div>
            )}
          </div>
          {shown.deleted && (
            <button type="button" className="button secondary" title={t.undoHelp} onClick={() => void undoDelete()}>
              {t.undo}
            </button>
          )}
          {shown.kind !== 'pending' && (
            <button type="button" className="icon-button" aria-label={t.close} onClick={() => setState({ toast: null })}>
              <Icon name="x" size={16} />
            </button>
          )}
        </div>
      )}
    </div>
  );
}

const ICONS = { success: 'circle-check', failure: 'circle-alert', pending: 'scissors' } as const;
