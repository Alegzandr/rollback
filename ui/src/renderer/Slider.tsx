import type { CSSProperties, InputHTMLAttributes } from 'react';

interface Props extends Omit<InputHTMLAttributes<HTMLInputElement>, 'type' | 'min' | 'max' | 'value' | 'onChange'> {
  /** The value, as the user reads it. */
  text: string;
  max: number;
  value: number;
  onValue: (value: number) => void;
}

/** A slider from 0 to `max`, by steps of 1. */
export function Slider({ text, max, value, onValue, ...others }: Props) {
  return (
    <div className="slider">
      <input
        {...others}
        type="range"
        min={0}
        max={max}
        value={value}
        aria-valuetext={text}
        style={{ '--filled': max > 0 ? value / max : 0 } as CSSProperties}
        onChange={(event) => onValue(event.target.valueAsNumber)}
      />
      <output htmlFor={others.id}>{text}</output>
    </div>
  );
}
