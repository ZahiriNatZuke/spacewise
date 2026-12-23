import { useEffect, useId, useRef } from 'react';
import type { ReactNode } from 'react';

import './dialog.css';

interface ModalDialogProps {
  title: string;
  children: ReactNode;
  actions: ReactNode;
  /** Texto a la izquierda del pie, junto a los botones (p. ej. «Paso 1 de 2»). */
  step?: ReactNode;
  /** Escape o clic fuera. Si falta, el diálogo solo se cierra con sus botones. */
  onDismiss?: () => void;
}

const FOCUSABLE =
  'button:not(:disabled), input:not(:disabled), select:not(:disabled), summary, [href]';

/** Open dialogs, in the order they were opened. */
const opened: HTMLElement[] = [];

/** The one that answers the keyboard: the last in sight (the tour keeps the real app hidden). */
const onTop = () => opened.filter((box) => box.closest('[hidden], [inert]') === null).at(-1);

/**
 * Diálogo modal accesible: foco dentro, Tab en círculo, Escape y devolución del foco. Las teclas se
 * escuchan en la ventana: el foco puede caer en `body` (REQ-044).
 */
export function ModalDialog({ title, children, actions, step, onDismiss }: ModalDialogProps) {
  const titleId = useId();
  const ref = useRef<HTMLDivElement>(null);

  const dismiss = useRef(onDismiss);
  useEffect(() => {
    dismiss.current = onDismiss;
  }, [onDismiss]);

  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    const box = ref.current;
    if (box === null) return;
    opened.push(box);
    (box.querySelector<HTMLElement>(FOCUSABLE) ?? box).focus();
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (onTop() !== box) return;
      // The popover of the guided tour has its own keys.
      if (event.target instanceof Element && event.target.closest('.driver-popover') !== null)
        return;
      if (event.key === 'Escape' && dismiss.current !== undefined) {
        event.preventDefault();
        event.stopPropagation();
        dismiss.current();
        return;
      }
      if (event.key !== 'Tab') return;
      const items = Array.from(box.querySelectorAll<HTMLElement>(FOCUSABLE));
      const first = items[0];
      const last = items[items.length - 1];
      if (first === undefined || last === undefined) return;
      const at = document.activeElement;
      if (at === box || !box.contains(at)) {
        event.preventDefault();
        (event.shiftKey ? last : first).focus();
        return;
      }
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };
    // Capture: before the Escape of whatever is behind (help panel, small items).
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('keydown', onKeyDown, true);
      opened.splice(opened.indexOf(box), 1);
      previous?.focus();
    };
  }, []);

  // The focused button may be gone or disabled by the work it started: the focus stays in the box.
  useEffect(() => {
    const box = ref.current;
    if (box === null || onTop() !== box) return;
    const at = document.activeElement;
    if (at === null || at === document.body || (box.contains(at) && at.matches(':disabled'))) {
      box.focus();
    }
  });

  return (
    <div className="dialog-scrim">
      <div
        className="dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        ref={ref}
      >
        <header className="dialog-head">
          <h2 id={titleId}>{title}</h2>
        </header>
        <div className="dialog-body">{children}</div>
        <footer className="dialog-foot">
          {step !== undefined && <span className="dialog-step">{step}</span>}
          <div className="dialog-actions">{actions}</div>
        </footer>
      </div>
    </div>
  );
}
