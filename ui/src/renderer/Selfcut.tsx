import { useState } from 'react';
import { Icon } from './Icon.tsx';
import { setState } from './store.ts';
import { t } from './text.ts';

interface Props {
  id: number;
  /** Why it has to wait. */
  blocked?: string;
  disabled?: boolean;
}

/** For more than a file to post: a real editor, in the browser. Only once the right moment is kept. */
export function Selfcut({ id, blocked, disabled }: Props) {
  const [opening, setOpening] = useState(false);
  const open = async () => {
    setOpening(true);
    const opened = await window.rollback.openInSelfcut(id);
    setOpening(false);
    setState({
      toast: opened
        ? { kind: 'success', title: t.selfcutOpened, text: t.selfcutOpenedHelp }
        : { kind: 'failure', title: t.selfcutFailed, text: t.clipIntact },
    });
  };
  return (
    <button
      type="button"
      className="button secondary"
      title={blocked ?? t.selfcutHelp}
      disabled={disabled || opening || blocked !== undefined}
      onClick={() => void open()}
    >
      <Icon name="square-arrow-out-up-right" size={16} />
      {t.selfcut}
    </button>
  );
}
