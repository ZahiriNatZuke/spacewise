import type { ReactNode } from 'react';

import './settings.css';

interface SettingRowProps {
  /** Id del título: nombra la sección y, con `labelledBy`, el control. */
  id: string;
  title: ReactNode;
  /** Nivel del título: 3 dentro de un grupo de Ajustes, 2 si cuelga del título de la pantalla. */
  level?: 2 | 3;
  hint?: ReactNode;
  /** Control a la derecha del texto. */
  control?: ReactNode;
  /** Name of the line for the tour (`data-tour`). */
  tour?: string;
  /** Lo que va debajo, a todo el ancho: listas, formularios y avisos. */
  children?: ReactNode;
}

/** Una línea de Ajustes: qué es, qué hace y su control. */
export function SettingRow({
  id,
  title,
  level = 3,
  hint,
  control,
  tour,
  children,
}: SettingRowProps) {
  const Title = level === 2 ? 'h2' : 'h3';
  return (
    <section className="settings-section" aria-labelledby={id} data-tour={tour}>
      <div className="settings-line">
        <div>
          <Title id={id}>{title}</Title>
          {hint !== undefined && <p className="settings-hint">{hint}</p>}
        </div>
        {control !== undefined && control !== false && (
          <div className="settings-control">{control}</div>
        )}
      </div>
      {children}
    </section>
  );
}
