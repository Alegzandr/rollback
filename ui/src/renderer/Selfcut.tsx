import { Icon } from './Icon.tsx';
import { setState } from './store.ts';
import { t } from './text.ts';

/** What comes after the right moment is kept: a real editor, in the browser. Never offered before. */
export function Selfcut({ id, primary = false, disabled }: { id: number; primary?: boolean; disabled?: boolean }) {
  if (!window.rollback.hasSelfcut) return null;
  const open = async () => {
    const opened = await window.rollback.openInSelfcut(id);
    setState({
      toast: opened
        ? { kind: 'success', title: t.selfcutOpened, text: t.selfcutOpenedHelp }
        : { kind: 'failure', title: t.selfcutFailed, text: t.clipIntact },
    });
  };
  const button = (
    <button type="button" className={primary ? 'button primary' : 'button secondary'} title={t.selfcutHelp} disabled={disabled} onClick={() => void open()}>
      <Icon name="square-arrow-out-up-right" size={16} />
      {t.selfcut}
    </button>
  );
  // As the main action of a screen, there is only room for its name.
  if (primary) return button;
  return (
    <div className="selfcut">
      {button}
      <span className="muted">{t.selfcutHelp}</span>
    </div>
  );
}
