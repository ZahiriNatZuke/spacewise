import type { ReactNode } from 'react';

import './settings.css';

interface SettingRowProps {
  /** Id del título: nombra la sección y, con `labelledBy`, el control. */
  id: string;
  title: ReactNode;
  hint?: ReactNode;
  /** Control a la derecha del texto. */
  control?: ReactNode;
  /** Lo que va debajo, a todo el ancho: listas, formularios y avisos. */
  children?: ReactNode;
}

/** Una línea de Ajustes: qué es, qué hace y su control. */
export function SettingRow({ id, title, hint, control, children }: SettingRowProps) {
  return (
    <section className="settings-section" aria-labelledby={id}>
      <div className="settings-line">
        <div>
          <h2 id={id}>{title}</h2>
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
