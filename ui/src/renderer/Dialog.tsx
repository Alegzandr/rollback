import { type ReactNode, useEffect, useRef } from 'react';
import { createPortal } from 'react-dom';

/** The browser's own dialog: it keeps the focus inside, and Escape cancels. It is drawn outside of the
 * row or the banner that asks, whose styles are not for it. */
export function Dialog({ title, onCancel, children }: { title: string; onCancel: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => ref.current?.showModal(), []);
  return createPortal(
    <dialog
      ref={ref}
      aria-labelledby="dialog-title"
      // The keys of the screen behind it.
      onKeyDown={(event) => event.stopPropagation()}
      onCancel={(event) => {
        event.preventDefault();
        onCancel();
      }}
    >
      <h2 id="dialog-title">{title}</h2>
      {children}
    </dialog>,
    document.body,
  );
}
