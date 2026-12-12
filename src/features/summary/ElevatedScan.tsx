import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';

interface ElevatedScanProps {
  letter: string;
  disabled?: boolean;
  onStart: (letter: string) => void;
}

/**
 * Acción secundaria y discreta: analizar con permisos de administrador. Solo aparece si existe el
 * ayudante junto a la app; el análisis normal sigue siendo el principal.
 */
export function ElevatedScan({ letter, disabled = false, onStart }: ElevatedScanProps) {
  const { api } = useApp();
  const { t } = useI18n();
  const [available, setAvailable] = useState(false);
  useEffect(() => {
    let alive = true;
    api.elevationAvailable().then(
      (ok) => alive && setAvailable(ok),
      () => alive && setAvailable(false),
    );
    return () => {
      alive = false;
    };
  }, [api]);
  if (!available) return null;
  return (
    <button
      type="button"
      className="link-btn elevated-scan"
      disabled={disabled}
      title={t('summary.elevatedScanHint')}
      onClick={() => onStart(letter)}
    >
      {t('summary.elevatedScan')}
    </button>
  );
}
