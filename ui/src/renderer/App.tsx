import { type ComponentType, useEffect, useLayoutEffect, useState } from 'react';
import { Export, ExportProgress, tellUnseen } from './Export.tsx';
import { Gallery } from './Gallery.tsx';
import { Icon } from './Icon.tsx';
import { Selfcut } from './Selfcut.tsx';
import { SettingsScreen } from './Settings.tsx';
import { getState, reload, setState, useStore } from './store.ts';
import { t } from './text.ts';
import { TopBar } from './TopBar.tsx';

const TOAST_MS = 4000;
/** With something to click. */
const OFFER_MS = 10_000;

/** The gallery is all that the first picture needs: the rest is loaded right after. */
const loadRecut = () => import('./recut/Recut.tsx');

export function App() {
  const ready = useStore((s) => s.snapshot !== null);
  const lost = useStore((s) => s.lost);
  const open = useStore((s) => s.ui.open?.id ?? null);
  const screen = useStore((s) => s.ui.screen);
  const [Recut, setRecut] = useState<ComponentType<{ id: number }> | null>(null);

  // The window is shown with something to look at, never blank.
  useLayoutEffect(() => {
    if (!ready && !lost) return;
    const frame = requestAnimationFrame(() => window.rollback.ready());
    void loadRecut().then((module) => setRecut(() => module.Recut));
    return () => cancelAnimationFrame(frame);
  }, [ready, lost]);
  useEffect(() => tellUnseen(getState().snapshot?.export), [ready]);

  if (ready && open !== null) {
    return (
      <>
        {Recut ? <Recut key={open} id={open} /> : <div className="recut" />}
        <ToastArea />
      </>
    );
  }
  return (
    <div className="shell">
      <TopBar />
      {lost && !ready ? <NoEngine /> : screen === 'settings' && ready ? <SettingsScreen /> : <Gallery />}
      <ToastArea />
    </div>
  );
}

function NoEngine() {
  return (
    <div className="content">
      <main className="message" role="alert">
        <p>{t.noEngine}</p>
        <button
          type="button"
          className="button primary"
          onClick={() => {
            window.rollback.startEngine();
            void reload();
          }}
        >
          {t.startEngine}
        </button>
      </main>
    </div>
  );
}

function ToastArea() {
  const toast = useStore((s) => s.toast);
  useEffect(() => {
    // A failure stays until it is read.
    if (toast?.kind !== 'success') return;
    // Nor does one whose menu is open.
    const hide = () => {
      if (document.querySelector('.toast :popover-open')) timer = window.setTimeout(hide, TOAST_MS);
      else setState({ toast: null });
    };
    let timer = window.setTimeout(hide, toast.kept === undefined && !toast.exported ? TOAST_MS : OFFER_MS);
    return () => clearTimeout(timer);
  }, [toast]);
  return (
    <div className="toast-area" role="status">
      <ExportProgress />
      {toast && (
        <div className={`toast ${toast.kind}`}>
          <Icon name={toast.kind === 'success' ? 'circle-check' : 'circle-alert'} />
          <div>
            <div className="strong">{toast.title}</div>
            <div className="muted">{toast.text}</div>
            {toast.kept !== undefined && (
              <div className="outcomes">
                <Export id={toast.kept} />
                <Selfcut id={toast.kept} />
              </div>
            )}
            {toast.exported && (
              <div className="outcomes">
                <button type="button" className="button secondary" onClick={() => window.rollback.showExport()}>
                  <Icon name="folder-open" size={16} />
                  {t.showFile}
                </button>
              </div>
            )}
          </div>
          <button type="button" className="icon-button" aria-label={t.close} onClick={() => setState({ toast: null })}>
            <Icon name="x" size={16} />
          </button>
        </div>
      )}
    </div>
  );
}
