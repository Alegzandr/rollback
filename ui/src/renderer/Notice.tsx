// The card at the bottom right: one at a time, and only for what does not show by itself.

import { useEffect, useRef, useState } from 'react';
import { Export, ExportProgress } from './Export.tsx';
import { redo, settle, undo } from './history.ts';
import { Icon, type IconName } from './Icon.tsx';
import { Selfcut } from './Selfcut.tsx';
import { type State, setState, useStore } from './store.ts';
import { t } from './text.ts';

/** Long enough to read it and to reach its button. */
const STAY_MS = 10_000;
/** As long as it takes to leave, in styles.css. */
const LEAVE_MS = 120;

type Shown = { failure: NonNullable<State['failure']> } | { offer: NonNullable<State['offer']> } | { news: NonNullable<State['news']> };

export function Notices() {
  const failure = useStore((s) => s.failure);
  const offer = useStore((s) => s.offer);
  const news = useStore((s) => s.news);
  // The others wait for their turn: their time only starts once they show.
  const now = failure ?? offer ?? news;
  const [shown, setShown] = useState<Shown | null>(null);
  const area = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (failure) return setShown({ failure });
    if (offer) return setShown({ offer });
    if (news) return setShown({ news });
    const timer = window.setTimeout(() => setShown(null), LEAVE_MS);
    return () => clearTimeout(timer);
  }, [failure, offer, news]);

  useEffect(() => {
    // A failure stays until it is read, and a wait until its end.
    if (!now || now === failure || (now === news && news.pending)) return;
    // Nor does one under the mouse, reached with the keyboard, or whose menu is open.
    const hide = () => {
      if (area.current?.querySelector('.notice:is(:hover, :has(:focus-visible, :popover-open))')) {
        timer = window.setTimeout(hide, 1000);
      } else if (now === offer) settle();
      else setState({ news: null });
    };
    let timer = window.setTimeout(hide, STAY_MS);
    return () => clearTimeout(timer);
  }, [now]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.repeat) return;
      const key = event.key.toLowerCase();
      if (key !== 'z' && key !== 'y') return;
      event.preventDefault();
      void (key === 'y' || event.shiftKey ? redo() : undo());
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  return (
    <div className="notices" role="status" ref={area}>
      {shown ? <Line shown={shown} leaving={!now} /> : <ExportProgress />}
    </div>
  );
}

function Line({ shown, leaving }: { shown: Shown; leaving: boolean }) {
  const className = leaving ? 'notice leaving' : 'notice';
  if ('failure' in shown) {
    const { title, text, retry } = shown.failure;
    const again = () => {
      setState({ failure: null });
      retry?.();
    };
    return (
      <div className={`${className} failure`} role="alert" inert={leaving}>
        <Said icon="circle-alert" title={title} text={text} />
        {retry && (
          <button type="button" className="button secondary" onClick={again}>
            {t.retry}
          </button>
        )}
        <Close onClick={() => setState({ failure: null })} />
      </div>
    );
  }
  if ('offer' in shown) {
    const { act, undone } = shown.offer;
    return (
      <div className={className} inert={leaving}>
        <Said icon="circle-check" {...(undone ? act.undone : act.done)} />
        {/* The same button: what was just undone comes back from the same place. */}
        <button
          type="button"
          className="button secondary"
          title={undone ? t.redoHelp : t.undoHelp}
          onClick={() => void (undone ? redo(act) : undo(act))}
        >
          {undone ? t.redo : t.undo}
        </button>
        <Close onClick={settle} />
      </div>
    );
  }
  const { title, text, kept, folder, pending } = shown.news;
  return (
    <div className={pending ? `${className} pending` : className} inert={leaving}>
      <Said icon={pending ? 'scissors' : 'circle-check'} title={title} text={text} />
      {kept !== undefined && (
        <>
          <Export id={kept} />
          <Selfcut id={kept} />
        </>
      )}
      {folder && (
        <button type="button" className="button secondary" onClick={folder}>
          <Icon name="folder-open" size={16} />
          {t.openFolder}
        </button>
      )}
      {!pending && <Close onClick={() => setState({ news: null })} />}
    </div>
  );
}

function Said({ icon, title, text }: { icon: IconName; title: string; text: string }) {
  return (
    <div className="said">
      <Icon name={icon} />
      <div className="strong">{title}</div>
      {text && <div className="muted">{text}</div>}
    </div>
  );
}

function Close({ onClick }: { onClick: () => void }) {
  return (
    <button type="button" className="icon-button" aria-label={t.close} title={t.close} onClick={onClick}>
      <Icon name="x" size={16} />
    </button>
  );
}
