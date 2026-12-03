import { useState, type CSSProperties } from 'react';

import { useI18n, type MessageKey } from '../../i18n';
import { SEGMENT_ORDER, type Segment, type SegmentKey } from './model';

export const LABEL: Record<SegmentKey, MessageKey> = {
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

const GIB = 1024 ** 3;
/** Un segmento lleva su nombre dentro si ocupa más de esta parte de la barra (maqueta: 7 %). */
const LABEL_MIN_FRACTION = 0.07;
/** Una costilla cada 10 GiB (token `--size-rib-step-gb`); con menos de esto de separación, no hay. */
const RIB_STEP = 10 * GIB;
const RIB_MIN_PERCENT = 0.4;

/** Marcas de la escala: 0, pasos redondos (1, 2 o 5 × 10ⁿ) y la capacidad al final. */
export function scaleTicks(capacity: number): number[] {
  if (capacity <= 0) return [0];
  const unit = 1024 ** Math.max(0, Math.floor(Math.log(capacity) / Math.log(1024)));
  const span = capacity / unit;
  const raw = span / 4;
  const pow = 10 ** Math.floor(Math.log10(raw));
  const step = ([1, 2, 5, 10].find((m) => m * pow >= raw) ?? 10) * pow * unit;
  const ticks = [0];
  for (let v = step; v < capacity * 0.92; v += step) ticks.push(v);
  ticks.push(capacity);
  return ticks;
}

/** Escala fina sobre la barra: 0, pasos redondos y la capacidad al final. */
export function StowScale({ capacity }: { capacity: number }) {
  const { bytes, number } = useI18n();
  return (
    <div className="stow-scale num" aria-hidden="true">
      {scaleTicks(capacity).map((v, i) => (
        <span
          key={v}
          className="stow-tick"
          style={{ insetInlineStart: `${capacity > 0 ? (v / capacity) * 100 : 0}%` }}
        >
          {i === 0 ? number(0) : bytes(v)}
        </span>
      ))}
    </div>
  );
}

/** Variable CSS de las costillas (una cada 10 GiB) para una barra de esta capacidad. */
export function ribStyle(capacity: number): CSSProperties {
  const ribPercent = capacity > 0 ? (RIB_STEP / capacity) * 100 : 0;
  return { '--rib-w': ribPercent >= RIB_MIN_PERCENT ? `${ribPercent}%` : '100%' } as CSSProperties;
}

/**
 * Barra de estiba (REQ-014, REQ-018): regla fina con escala de 0 a la capacidad, segmentos por
 * categoría con su nombre dentro cuando cabe, leyenda sin las categorías vacías y vista de tabla.
 */
export function StowBar({ segments, capacity }: { segments: Segment[]; capacity: number }) {
  const { t, bytes, number } = useI18n();
  const [active, setActive] = useState<SegmentKey | null>(null);
  const [asTable, setAsTable] = useState(false);
  const byKey = new Map(segments.map((s) => [s.key, s]));
  const ordered = SEGMENT_ORDER.map((key) => byKey.get(key)).filter(
    (s): s is Segment => s !== undefined,
  );
  const shown = ordered.filter((s) => s.bytes > 0);
  const percent = (fraction: number) => `${number(fraction * 100, 1)} %`;
  const barStyle = ribStyle(capacity);
  const free = byKey.get('free')?.bytes ?? 0;
  const used = Math.max(0, capacity - free);

  return (
    <section className="stow" aria-labelledby="stow-title">
      <div className="stow-h">
        <h2 id="stow-title" className="stow-title">
          {t('summary.barTitle')}
        </h2>
        <button
          type="button"
          className="btn-ghost btn-sm"
          aria-pressed={asTable}
          onClick={() => setAsTable((v) => !v)}
        >
          {t('summary.viewAsTable')}
        </button>
      </div>
      <StowScale capacity={capacity} />
      <div className="stow-bar" role="group" aria-label={t('summary.barTitle')} style={barStyle}>
        {shown.map((s) => (
          <div
            key={s.key}
            className="stow-seg"
            data-category={s.key}
            data-dim={active !== null && active !== s.key ? 'true' : 'false'}
            style={{ flexGrow: s.bytes }}
            title={`${t(LABEL[s.key])}: ${bytes(s.bytes)}`}
          >
            {s.fraction > LABEL_MIN_FRACTION && s.key !== 'free' && (
              <span className="stow-seg-label" aria-hidden="true">
                {t(LABEL[s.key])}
              </span>
            )}
          </div>
        ))}
      </div>
      <p className="stow-foot">
        <span>{t('summary.usedOf', { used: bytes(used), total: bytes(capacity) })}</span>
        <span>{t('drives.free', { size: bytes(free) })}</span>
      </p>
      {asTable ? (
        <table className="stow-table" aria-labelledby="stow-title">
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
                <td className="num">{bytes(s.bytes)}</td>
                <td className="num">{percent(s.fraction)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <ul className="stow-legend">
          {shown.map((s) => (
            <li key={s.key}>
              <button
                type="button"
                className="stow-legend-item"
                data-on={active === s.key ? 'true' : 'false'}
                onMouseEnter={() => setActive(s.key)}
                onMouseLeave={() => setActive(null)}
                onFocus={() => setActive(s.key)}
                onBlur={() => setActive(null)}
                title={percent(s.fraction)}
              >
                <span className="swatch" data-category={s.key} aria-hidden="true" />
                <span className="stow-legend-name">{t(LABEL[s.key])}</span>
                <span className="stow-legend-value">{bytes(s.bytes)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
