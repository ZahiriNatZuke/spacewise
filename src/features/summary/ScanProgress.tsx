import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import type { ProgressEvent } from '../../ipc/types';

interface Props {
  progress: ProgressEvent | null;
  cancelling: boolean;
  onCancel: () => void;
}

/** Resultados parciales del escaneo (REQ-005): tamaño acumulado, nodos mayores y «Cancelar». */
export function ScanProgress({ progress, cancelling, onCancel }: Props) {
  const { t, bytes, number } = useI18n();
  return (
    <section className="scan-progress" aria-labelledby="scan-progress-title">
      <h2 id="scan-progress-title" className="section-title">
        {t('summary.scanning')}
      </h2>
      <p role="status" className="scan-total">
        {progress === null
          ? t('summary.scanWaiting')
          : t('summary.scanAccumulated', {
              size: bytes(progress.allocated_bytes),
              entries: number(progress.entries, 0),
            })}
      </p>
      {progress !== null && progress.top.length > 0 && (
        <>
          <h3 className="section-subtitle">{t('summary.scanLargest')}</h3>
          <ol className="scan-top">
            {progress.top.map((node) => (
              <li key={node.name}>
                <UntrustedText value={node.name} />
                <span className="figure">{bytes(node.allocated_bytes)}</span>
              </li>
            ))}
          </ol>
        </>
      )}
      <button type="button" className="btn" disabled={cancelling} onClick={onCancel}>
        {cancelling ? t('summary.cancelling') : t('summary.cancel')}
      </button>
    </section>
  );
}
