import { useI18n, type MessageKey } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import type { CandidateDto, Risk } from '../../ipc/types';
import { ruleLoses, ruleName } from '../rule-name';

const RISK: Record<Risk, MessageKey> = {
  seguro: 'summary.risk.safe',
  revisar: 'summary.risk.review',
  peligroso: 'summary.risk.danger',
};

/** Lista de recomendaciones por espacio recuperable (REQ-015). Solo informa: no ofrece acciones. */
export function Recommendations({ items }: { items: CandidateDto[] }) {
  const { t, lang, bytes } = useI18n();
  const sorted = [...items].sort((a, b) => b.freeable_bytes - a.freeable_bytes);
  return (
    <section className="recs" aria-labelledby="recs-title">
      <h2 id="recs-title" className="section-title">
        {t('summary.recsTitle')}
      </h2>
      {sorted.length === 0 ? (
        <p>{t('summary.recsEmpty')}</p>
      ) : (
        <ol className="recs-list">
          {sorted.map((c) => {
            const loses = ruleLoses(c, lang, t);
            return (
              <li key={c.id} className="rec" data-risk={c.risk}>
                <div className="rec-head">
                  <h3 className="rec-name">
                    <UntrustedText value={ruleName(c, lang, t)} />
                    {c.protected && (
                      <span className="lock" role="img" aria-label={t('summary.protected')} />
                    )}
                  </h3>
                  <span className="figure rec-size">{bytes(c.freeable_bytes)}</span>
                </div>
                <p className="rec-path">
                  <UntrustedText value={c.path} />
                </p>
                <p className="rec-meta">
                  <span className="risk" data-risk={c.risk}>
                    {t(RISK[c.risk])}
                  </span>
                  <span>
                    {c.regenerates ? t('summary.regenerates') : t('summary.noRegenerate')}
                  </span>
                </p>
                <p className="rec-loses">
                  {loses === null ? t('summary.losesUnknown') : <UntrustedText value={loses} />}
                </p>
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}
