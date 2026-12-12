import { useEffect, useState } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import type { DriveDto } from '../../ipc/types';
import { canScan } from './DriveList';

interface ElevatedScanProps {
  drive: DriveDto;
  disabled?: boolean;
  onStart: (letter: string) => void;
}

/**
 * Acción secundaria y discreta: analizar con permisos de administrador. Solo aparece si existe el
 * ayudante junto a la app y la unidad se puede escanear y tiene MFT: una unidad de red se recorre
 * sin permisos (REQ-099). El análisis normal sigue siendo el principal.
 */
export function ElevatedScan({ drive, disabled = false, onStart }: ElevatedScanProps) {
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
  if (!available || drive.class === 'network' || !canScan(drive)) return null;
  return (
    <button
      type="button"
      className="link-btn elevated-scan"
      disabled={disabled}
      title={t('summary.elevatedScanHint')}
      onClick={() => onStart(drive.letter)}
    >
      {t('summary.elevatedScan')}
    </button>
  );
}
