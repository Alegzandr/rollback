import { Icon } from './Icon.tsx';
import { setState } from './store.ts';
import { t } from './text.ts';

interface Props {
  id: number;
  /** In a row of buttons, where only its name fits. */
  short?: boolean;
  /** Why it has to wait. */
  blocked?: string;
  disabled?: boolean;
}

/** What comes after the right moment is kept: a real editor, in the browser. Never offered before. */
export function Selfcut({ id, short = false, blocked, disabled }: Props) {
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
    <button
      type="button"
      className="button secondary"
      title={blocked ?? t.selfcutHelp}
      disabled={disabled || blocked !== undefined}
      onClick={() => void open()}
    >
      <Icon name="square-arrow-out-up-right" size={16} />
      {t.selfcut}
    </button>
  );
  if (short) return button;
  return (
    <div className="selfcut">
      {button}
      <span className="muted">{t.selfcutHelp}</span>
    </div>
  );
}
