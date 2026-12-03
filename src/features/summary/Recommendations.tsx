import { useI18n } from '../../i18n';
import type { CandidateDto } from '../../ipc/types';
import { StateMessage } from '../../components/StateMessage';
import { CandidateTable } from '../cleanup/CandidateTable';

/**
 * «Qué se puede liberar», por espacio recuperable (REQ-015), con la misma tabla que Limpieza pero
 * sin casillas: aquí solo se informa; se elige y se limpia en Limpieza.
 */
export function Recommendations({ items }: { items: CandidateDto[] }) {
  const { t } = useI18n();
  const sorted = [...items].sort((a, b) => b.freeable_bytes - a.freeable_bytes);
  return (
    <section className="recs" aria-labelledby="recs-title">
      <div className="section-h">
        <h2 id="recs-title" className="section-title">
          {t('summary.recsTitle')}
        </h2>
        <p className="section-hint">{t('summary.recsHint')}</p>
      </div>
      {sorted.length === 0 ? (
        <StateMessage title={t('summary.recsEmpty')} />
      ) : (
        <CandidateTable items={sorted} labelledBy="recs-title" />
      )}
    </section>
  );
}
