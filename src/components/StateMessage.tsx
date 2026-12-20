import type { ReactNode } from 'react';

import { Loader } from './Loader';

export type StateKind = 'empty' | 'loading' | 'error';

export interface StateMessageProps {
  /** `empty` (por defecto), `loading` (aria-busy, sin role para no robar el foco de los avisos role=status) o `error` (role=alert). */
  kind?: StateKind;
  /** Frase corta. Ya traducida: el componente no toca i18n. */
  title: ReactNode;
  /** Explicación opcional, en una o dos frases. */
  text?: ReactNode;
  /** Icono de trazo fino propio; si falta, se usa el de `kind`. Pasa `null` para no pintar ninguno. */
  icon?: ReactNode | null;
  /** Acción opcional (p. ej. Reintentar): se pinta como botón de la regla base. */
  action?: {
    label: string;
    onClick: () => void;
    disabled?: boolean;
    primary?: boolean;
    /** Name of the button for the tour (`data-tour`). */
    tour?: string;
  };
  /** Clase extra para la pantalla que lo usa. */
  className?: string;
}

const ICONS: Record<StateKind, ReactNode | null> = {
  empty: <path d="M4 7.5h5l2 2h9v9H4zM4 7.5v-2h5" />,
  loading: null,
  error: <path d="M12 4 3.5 19h17zM12 10v4M12 16.6v.1" />,
};

/**
 * Estado vacío, cargando o error con la clase `.state`: centrado, en `--color-ink-2`.
 *
 * Uso en una pantalla:
 *   <StateMessage kind="empty" title={t('x.emptyTitle')} text={t('x.emptyText')} />
 *   <StateMessage kind="loading" title={t('x.loading')} />
 *   <StateMessage kind="error" title={t('x.error')} action={{ label: t('x.retry'), onClick: retry }} />
 *
 * El texto que venga del disco o del backend no se pasa aquí en bruto: envuélvelo en `UntrustedText`.
 */
export function StateMessage({
  kind = 'empty',
  title,
  text,
  icon,
  action,
  className,
}: StateMessageProps) {
  const role = kind === 'error' ? 'alert' : undefined;
  const glyph = icon === undefined ? ICONS[kind] : icon;
  return (
    <div
      className={className === undefined ? 'state' : `state ${className}`}
      data-tone={kind}
      role={role}
      aria-busy={kind === 'loading' ? true : undefined}
    >
      {kind === 'loading' && icon === undefined && <Loader size="lg" />}
      {glyph !== null && (
        <svg className="state-icon" viewBox="0 0 24 24" aria-hidden="true">
          {glyph}
        </svg>
      )}
      <p className="state-title">{title}</p>
      {text !== undefined && <p className="state-text">{text}</p>}
      {action !== undefined && (
        <button
          type="button"
          className={`${action.primary === true ? 'btn-primary' : 'btn-ghost'} state-action`}
          disabled={action.disabled}
          data-tour={action.tour}
          onClick={action.onClick}
        >
          {action.label}
        </button>
      )}
    </div>
  );
}
