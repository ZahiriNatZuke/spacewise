import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';

interface Props {
  /** Cuándo terminó el escaneo guardado que está en memoria. */
  finishedAtMs: number;
  /** «Analizar ahora»: escanea la unidad de nuevo. */
  onScanNow: () => void;
  /** Ya hay un escaneo en marcha. */
  disabled?: boolean;
}

/**
 * Limpieza sobre un escaneo guardado (REQ-084): sus datos pueden haber cambiado, así que no se
 * ofrece vista previa ni limpieza, solo volver a analizar. El backend rechaza igualmente cualquier
 * orden sobre un escaneo que no sea el vivo de esta sesión.
 */
export function SavedScanNotice({ finishedAtMs, onScanNow, disabled = false }: Props) {
  const { t, date } = useI18n();
  return (
    <div role="status">
      <StateMessage
        title={t('cleanup.savedTitle', { date: date(finishedAtMs) })}
        text={t('cleanup.savedText')}
        action={{ label: t('cleanup.scanNow'), onClick: onScanNow, disabled }}
      />
    </div>
  );
}
