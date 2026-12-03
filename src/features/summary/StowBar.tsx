import { useState } from 'react';

import { useI18n, type MessageKey } from '../../i18n';
import { SEGMENT_ORDER, type Segment, type SegmentKey } from './model';

const LABEL: Record<SegmentKey, MessageKey> = {
  games: 'summary.cat.games',
  apps: 'summary.cat.apps',
  system: 'summary.cat.system',
  dev: 'summary.cat.dev',
  other: 'summary.cat.other',
  cache: 'summary.cat.cache',
  personal: 'summary.cat.personal',
  cloud: 'summary.cat.cloud',
  unaccounted: 'summary.cat.unaccounted',
  free: 'summary.cat.free',
};

/** Barra segmentada por categorías con leyenda y vista de tabla (REQ-014, REQ-018). */
export function StowBar({ segments }: { segments: Segment[] }) {
  const { t, bytes, number } = useI18n();
  const [active, setActive] = useState<SegmentKey | null>(null);
  const [asTable, setAsTable] = useState(false);
  const byKey = new Map(segments.map((s) => [s.key, s]));
  const ordered = SEGMENT_ORDER.map((key) => byKey.get(key)).filter(
    (s): s is Segment => s !== undefined,
  );
  const percent = (fraction: number) => `${number(fraction * 100, 1)} %`;

  return (
    <section className="stow" aria-labelledby="stow-title">
      <h2 id="stow-title" className="section-title">
        {t('summary.barTitle')}
      </h2>
      <div className="stow-bar" role="group" aria-label={t('summary.barTitle')}>
        {ordered
          .filter((s) => s.bytes > 0)
          .map((s) => (
            <div
              key={s.key}
              className="stow-seg"
              data-category={s.key}
              data-dim={active !== null && active !== s.key ? 'true' : 'false'}
              style={{ flexGrow: s.bytes }}
              title={`${t(LABEL[s.key])}: ${bytes(s.bytes)}`}
            />
          ))}
      </div>
      <button
        type="button"
        className="btn btn-quiet"
        aria-pressed={asTable}
        onClick={() => setAsTable((v) => !v)}
      >
        {t('summary.viewAsTable')}
      </button>
      {asTable ? (
        <table className="stow-table">
          <thead>
            <tr>
              <th scope="col">{t('summary.colCategory')}</th>
              <th scope="col">{t('summary.colSize')}</th>
              <th scope="col">{t('summary.colShare')}</th>
            </tr>
          </thead>
          <tbody>
            {ordered.map((s) => (
              <tr key={s.key}>
                <th scope="row">{t(LABEL[s.key])}</th>
                <td className="figure">{bytes(s.bytes)}</td>
                <td className="figure">{percent(s.fraction)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <ul className="stow-legend">
          {ordered.map((s) => (
            <li key={s.key}>
              <button
                type="button"
                className="stow-legend-item"
                data-empty={s.bytes === 0 ? 'true' : 'false'}
                onMouseEnter={() => setActive(s.key)}
                onMouseLeave={() => setActive(null)}
                onFocus={() => setActive(s.key)}
                onBlur={() => setActive(null)}
              >
                <span className="swatch" data-category={s.key} aria-hidden="true" />
                <span className="stow-legend-name">{t(LABEL[s.key])}</span>
                <span className="figure">{bytes(s.bytes)}</span>
                <span className="figure">{percent(s.fraction)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
