import { type ComponentType, useEffect, useLayoutEffect, useState } from 'react';
import type { Export } from '../shared/types.ts';
import { Gallery } from './Gallery.tsx';
import { Icon } from './Icon.tsx';
import { SettingsScreen } from './Settings.tsx';
import { reload, setState, useStore, watchExports } from './store.ts';
import { t } from './text.ts';
import { TopBar } from './TopBar.tsx';

const TOAST_MS = 4000;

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

  useEffect(() => (ready ? watchExports(announce) : undefined), [ready]);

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

function announce(item: Export): void {
  if (item.state === 'done' && item.destination === 'moment') {
    setState({ toast: { kind: 'success', title: t.kept(item.size), text: t.keptHelp } });
  } else if (item.state === 'done') {
    window.rollback.showExport(item.id);
    const title = t.exported(t[item.destination], item.size);
    setState({ toast: { kind: 'success', title, text: t.exportedHelp } });
  } else if (item.state === 'failed') {
    const reasons: Record<string, string> = { diskFull: t.exportDiskFull,
      clipMissing: t.exportClipMissing,
      recycleFailed: t.recycleFailed,
    };
    const title = reasons[item.code ?? ''] ?? (item.destination === 'moment' ? t.keepFailed : t.exportFailed);
    setState({ toast: { kind: 'failure', title, text: t.exportFailedHelp } });
  }
}

function ToastArea() {
  const toast = useStore((s) => s.toast);
  useEffect(() => {
    // A failure stays until it is read.
    if (toast?.kind !== 'success') return;
    const timer = setTimeout(() => setState({ toast: null }), TOAST_MS);
    return () => clearTimeout(timer);
  }, [toast]);
  return (
    <div className="toast-area" role="status">
      {toast && (
        <div className={`toast ${toast.kind}`}>
          <Icon name={toast.kind === 'success' ? 'circle-check' : 'circle-alert'} />
          <div>
            <div className="strong">{toast.title}</div>
            <div className="muted">{toast.text}</div>
          </div>
          <button type="button" className="icon-button" aria-label={t.close} onClick={() => setState({ toast: null })}>
            <Icon name="x" size={16} />
          </button>
        </div>
      )}
    </div>
  );
}
