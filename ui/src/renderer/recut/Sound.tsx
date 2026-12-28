import { useId, useRef } from 'react';
import { percent } from '../format.ts';
import { Icon, type IconName } from '../Icon.tsx';
import { t } from '../text.ts';

interface Props {
  label: string;
  icon: IconName;
  mutedIcon: IconName;
  /** From 0 to 1. */
  volume: number;
  onChange: (volume: number) => void;
}

export function Sound({ label, icon, mutedIcon, volume, onChange }: Props) {
  const id = useId();
  const before = useRef(volume || 1);
  if (volume > 0) before.current = volume;
  const muted = volume === 0;
  return (
    <div className="sound">
      <button
        type="button"
        className="icon-button"
        aria-label={muted ? t.unmute(label) : t.mute(label)}
        title={muted ? t.unmute(label) : t.mute(label)}
        onClick={() => onChange(muted ? before.current : 0)}
      >
        <Icon name={muted ? mutedIcon : icon} />
      </button>
      <label className="label" htmlFor={id}>
        {label}
      </label>
      <input
        id={id}
        type="range"
        min={0}
        max={100}
        value={Math.round(volume * 100)}
        onChange={(event) => onChange(event.target.valueAsNumber / 100)}
      />
      <span className="muted">{muted ? t.muted : percent(volume)}</span>
    </div>
  );
}
