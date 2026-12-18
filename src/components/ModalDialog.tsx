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

const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), summary, [href]';

/** Diálogo modal accesible: foco dentro, Tab en círculo, Escape y devolución del foco. */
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
    box.querySelector<HTMLElement>(FOCUSABLE)?.focus();
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Escape' && dismiss.current !== undefined) {
        event.stopPropagation();
        dismiss.current();
        return;
      }
      if (event.key !== 'Tab') return;
      const items = Array.from(box.querySelectorAll<HTMLElement>(FOCUSABLE));
      const first = items[0];
      const last = items[items.length - 1];
      if (first === undefined || last === undefined) return;
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };
    box.addEventListener('keydown', onKeyDown);
    return () => {
      box.removeEventListener('keydown', onKeyDown);
      previous?.focus();
    };
  }, []);

  return (
    <div className="dialog-scrim">
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby={titleId} ref={ref}>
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
