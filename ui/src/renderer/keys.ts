// Turns a key press into the text of a shortcut, as engine/src/shortcut.rs reads it.

const NAMES: Record<string, string> = {
  Backspace: 'Backspace',
  Tab: 'Tab',
  Enter: 'Enter',
  Pause: 'Pause',
  Space: 'Space',
  PageUp: 'PageUp',
  PageDown: 'PageDown',
  End: 'End',
  Home: 'Home',
  ArrowLeft: 'Left',
  ArrowUp: 'Up',
  ArrowRight: 'Right',
  ArrowDown: 'Down',
  PrintScreen: 'PrintScreen',
  Insert: 'Insert',
  Delete: 'Delete',
  NumpadMultiply: 'NumMultiply',
  NumpadAdd: 'NumAdd',
  NumpadSubtract: 'NumSubtract',
  NumpadDecimal: 'NumDecimal',
  NumpadDivide: 'NumDivide',
  ScrollLock: 'ScrollLock',
  MediaTrackNext: 'MediaNext',
  MediaTrackPrevious: 'MediaPrevious',
  MediaStop: 'MediaStop',
  MediaPlayPause: 'MediaPlay',
};

const MODIFIERS = new Set(['Control', 'Alt', 'AltGraph', 'Shift', 'Meta']);

export interface Press {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** `null` while only modifiers are held. Unknown keys give their own name, which the engine
 * refuses with an explanation. */
export function shortcutOf(press: Press): string | null {
  if (MODIFIERS.has(press.key)) return null;
  const parts = [
    press.ctrlKey && 'Ctrl',
    press.altKey && 'Alt',
    press.shiftKey && 'Shift',
    press.metaKey && 'Win',
    keyName(press),
  ];
  return parts.filter(Boolean).join('+');
}

function keyName({ key, code }: Press): string {
  if (/^F\d+$/.test(code)) return code;
  const digit = /^(Digit|Numpad)(\d)$/.exec(code);
  if (digit) return digit[1] === 'Numpad' ? `Num${digit[2]}` : digit[2]!;
  // The letter written on the key, which changes place from one keyboard to another.
  if (/^[a-z]$/i.test(key)) return key.toUpperCase();
  return NAMES[code] ?? code;
}
