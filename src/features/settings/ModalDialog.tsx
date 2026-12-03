import { useEffect, useId, useRef } from 'react';
import type { ReactNode } from 'react';

interface ModalDialogProps {
  title: string;
  children: ReactNode;
  actions: ReactNode;
  /** Escape o clic fuera. Si falta, el diálogo solo se cierra con sus botones. */
  onDismiss?: () => void;
}

const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), [href]';

/** Diálogo modal accesible: foco dentro, Tab en círculo, Escape y devolución del foco. */
export function ModalDialog({ title, children, actions, onDismiss }: ModalDialogProps) {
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
    <div className="settings-scrim">
      <div
        className="settings-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        ref={ref}
      >
        <header className="settings-dialog-head">
          <h2 id={titleId}>{title}</h2>
        </header>
        <div className="settings-dialog-body">{children}</div>
        <div className="settings-dialog-actions">{actions}</div>
      </div>
    </div>
  );
}
