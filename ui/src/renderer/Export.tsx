import { type KeyboardEvent, useId, useRef } from 'react';
import { type Destination, DESTINATIONS, type Export as Exported, MAX_LENGTH } from '../shared/types.ts';
import { Icon } from './Icon.tsx';
import { isNarrow, sizeOf } from './shape.ts';
import { call, getState, on, Refused, setState, useStore } from './store.ts';
import { t } from './text.ts';

interface Props {
  id: number;
  /** Why it has to wait. */
  blocked?: string;
  disabled?: boolean;
}

/** A file ready to post, one click after the choice of a site: nothing to set. */
export function Export({ id, blocked, disabled }: Props) {
  const clip = useStore((s) => s.snapshot?.clips.find((other) => other.id === id));
  const running = useStore((s) => s.snapshot?.export?.state === 'running');
  const menu = useRef<HTMLDivElement>(null);
  const name = useId();
  const reason = blocked ?? (running ? t.exportBusy : undefined);
  if (!clip) return null;

  // The keys of the re-cut screen would leave it, or play the clip, behind the menu.
  const onKey = (event: KeyboardEvent) => {
    if (menu.current?.matches(':popover-open')) event.stopPropagation();
  };
  const run = (destination: Destination) => {
    menu.current?.hidePopover();
    const stretch = isNarrow(clip) && !getState().ui.unstretched.includes(sizeOf(clip));
    setState({ toast: null });
    call('export.start', { clipId: id, destination, stretch }).catch((error) =>
      showFailure(error instanceof Refused ? error.code : null),
    );
  };
  return (
    <div className="export" onKeyDown={onKey}>
      <button
        type="button"
        className="button secondary"
        title={reason ?? t.exportHelp}
        disabled={disabled || reason !== undefined}
        popoverTarget={name}
      >
        <Icon name="share-2" size={16} />
        {t.exportFor}
      </button>
      <div ref={menu} id={name} className="export-menu" popover="auto" role="group" aria-label={t.exportFor}>
        {DESTINATIONS.map((destination) => {
          const most = MAX_LENGTH[destination];
          const tooLong = most !== undefined && clip.duration > most;
          return (
            <button key={destination} type="button" disabled={tooLong} onClick={() => run(destination)}>
              <span className="strong">{t[destination]}</span>
              <span className="muted">{tooLong ? t.tooLong(most) : t[`${destination}Help`]}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Goes on wherever the user is, and when the window is closed. */
export function ExportProgress() {
  const now = useStore((s) => s.snapshot?.export);
  if (now?.state !== 'running') return null;
  const title = t.exporting(t[now.destination]);
  return (
    <div className="toast progress">
      <div className="grow">
        <div className="strong">{title}</div>
        <div className="gauge" role="progressbar" aria-label={title} aria-valuenow={Math.round(now.progress * 100)}>
          <div style={{ width: `${now.progress * 100}%` }} />
        </div>
      </div>
      <button type="button" className="button ghost" onClick={() => void call('export.cancel').catch(() => {})}>
        {t.cancel}
      </button>
    </div>
  );
}

function showFailure(code: string | null): void {
  const reasons: Record<string, string> = {
    diskFull: t.exportDiskFull,
    clipMissing: t.clipMissing,
    clipBusy: t.clipBusy,
    exportBusy: t.exportBusy,
  };
  setState({ toast: { kind: 'failure', title: reasons[code ?? ''] ?? t.exportFailed, text: t.clipIntact } });
}

function tellEnd(now: Exported): void {
  if (now.state === 'failed') showFailure(now.code);
  if (now.state !== 'done') return;
  const title = t.exported(t[now.destination], now.size);
  setState({ toast: { kind: 'success', title, text: t.exportedHelp, exported: true } });
}
on('export', tellEnd);

/** Once the window is back, after a game for example. */
export function tellUnseen(now: Exported | null | undefined): void {
  if (!now?.unseen) return;
  tellEnd(now);
  void call('export.seen').catch(() => {});
}
