import { useState } from 'react';
import type { Snapshot } from '../shared/types.ts';
import { Dialog } from './Dialog.tsx';
import { Icon } from './Icon.tsx';
import { useRestart } from './restart.ts';
import { call, go, useStore } from './store.ts';
import { appName, shortcutName, t } from './text.ts';

interface Warning {
  title: string;
  text: string;
  action?: { label: string; run: () => void };
}

/** The most serious thing to say, one at a time: the next one shows up once it is solved. */
function warningOf(snapshot: Snapshot, favorites: boolean, clean: () => void): Warning | null {
  const { space, folder, settings, status, problem } = snapshot;
  const toSettings = () => go({ screen: 'settings', scroll: 0 });
  // The engine gives its state once per second: nothing to say before it does.
  if (status.screenWidth > 0 && !status.shortcut) {
    const action = { label: t.changeKey, run: toSettings };
    return { title: t.shortcutTaken(shortcutName(settings.shortcut)), text: t.shortcutTakenHelp, action };
  }
  if (problem === 'diskFull') return { title: t.diskFull, text: t.diskFullHelp };
  if (problem === 'notSaved') return { title: t.notSaved, text: t.notSavedHelp };
  if (snapshot.hiddenGame) return { title: t.gameHidden(appName(snapshot.hiddenGame)), text: t.gameHiddenHelp };
  if (folder.missing) {
    const action = { label: t.changeFolder, run: toSettings };
    return { title: t.folderMissing(folder.path), text: t.folderMissingHelp(folder.default), action };
  }
  if (space.recycleFailed) return { title: t.recycleFailed, text: t.recycleFailedHelp };
  if (space.low) return { title: t.diskLow(space.free), text: t.diskLowHelp };
  if (space.paused) {
    const action = { label: t.seeFavorites, run: () => go({ favorites: true, scroll: 0 }) };
    return {
      title: t.favoritesFull(space.favorites, space.limit),
      text: t.favoritesFullHelp,
      ...(!favorites && { action }),
    };
  }
  if (space.excessClips > 0) {
    return { title: t.overLimit(space.excessClips), text: t.overLimitHelp(space.excessClips), action: { label: t.cleanNow, run: clean } };
  }
  return null;
}

export function Banner() {
  const snapshot = useStore((s) => s.snapshot);
  const favorites = useStore((s) => s.ui.favorites);
  const [asking, setAsking] = useState(false);
  const lost = useStore((s) => s.lost);
  const [starting, start] = useRestart();
  const warning = snapshot && warningOf(snapshot, favorites, () => setAsking(true));
  // The clips shown are the last ones known: nothing else works without the engine.
  if (lost && snapshot) {
    return (
      <div className="banner" role="alert">
        <Icon name="triangle-alert" />
        <div className="grow">{t.noEngine}</div>
        <button type="button" className="button secondary" disabled={starting} onClick={start}>
          {starting ? t.startingEngine : t.startEngine}
        </button>
      </div>
    );
  }
  if (!warning) return null;
  return (
    <div className="banner" role="alert">
      <Icon name="triangle-alert" />
      <div className="grow">
        <b>{warning.title}</b> {warning.text}
      </div>
      {warning.action && (
        <button type="button" className="button secondary" onClick={warning.action.run}>
          {warning.action.label}
        </button>
      )}
      {asking && (
        <Dialog title={t.cleanTitle(snapshot.space.excessClips)} onCancel={() => setAsking(false)}>
          <p>{t.cleanText(snapshot.space.excess)}</p>
          <div className="dialog-buttons">
            <button type="button" className="button ghost" onClick={() => setAsking(false)}>
              {t.cancel}
            </button>
            <button
              type="button"
              className="button destructive"
              onClick={() => {
                setAsking(false);
                void call('cleanup.run').catch(() => {});
              }}
            >
              {t.clean}
            </button>
          </div>
        </Dialog>
      )}
    </div>
  );
}
