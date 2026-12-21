import { useEffect, useRef, useState, type CSSProperties } from 'react';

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
/** Un segmento lleva su nombre dentro si mide al menos esto, en píxeles (DESIGN.md: 96 px). */
const LABEL_MIN_PX = 96;
/** Las fracciones suman 1 salvo redondeo: con un factor grande la barra se llena entera. */
const GROW = 1000;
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

/** Ancho en píxeles de un elemento, al día con su tamaño (0 mientras no se pueda medir). */
/** Por debajo de esta parte de lo usado, la diferencia no se explica. */
const EXTRA_SHARE = 0.005;

function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const el = ref.current;
    if (el === null) return;
    setWidth(el.getBoundingClientRect().width);
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => setWidth(el.getBoundingClientRect().width));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  return [ref, width] as const;
}

interface StowBarProps {
  segments: Segment[];
  capacity: number;
  /** Categoría señalada (barra, leyenda o filas); el resto baja al 35 %. Sin esto, la barra lo lleva sola. */
  active?: SegmentKey | null;
  onActive?: (key: SegmentKey | null) => void;
  /** Animación de estiba: los segmentos entran de izquierda a derecha y las costillas al final. */
  animate?: boolean;
  /** Fecha de las cifras si no son de ahora: «libres el 13 dic» (REQ-023). */
  asOf?: string;
  /** Con esto, «Sistema y no contabilizado» ofrece ver más como administrador (REQ-024). */
  onElevated?: () => void;
  /** Opens the explanation of the difference with the figures of Windows. */
  onLearnMore?: () => void;
}

/**
 * Barra de estiba (REQ-014, REQ-018): regla fina con escala de 0 a la capacidad, segmentos por
 * categoría con su nombre dentro cuando caben (≥ 96 px), costillas cada 10 GB, leyenda con las categorías
 * que tienen espacio (más «Libre»; las vacías no salen), nombre, cifra y porcentaje, y vista de tabla.
 */
export function StowBar({
  segments,
  capacity,
  active: activeProp,
  onActive,
  animate = false,
  asOf,
  onElevated,
  onLearnMore,
}: StowBarProps) {
  const { t, bytes, number } = useI18n();
  const [own, setOwn] = useState<SegmentKey | null>(null);
  const active = activeProp === undefined ? own : activeProp;
  const setActive = (key: SegmentKey | null) => {
    setOwn(key);
    onActive?.(key);
  };
  const [asTable, setAsTable] = useState(false);
  const [barRef, barWidth] = useWidth<HTMLDivElement>();
  const byKey = new Map(segments.map((s) => [s.key, s]));
  const ordered = SEGMENT_ORDER.map(
    (key): Segment => byKey.get(key) ?? { key, bytes: 0, fraction: 0 },
  );
  const shown = ordered.filter((s) => s.bytes > 0);
  // La barra se ajusta para caber; el porcentaje es el de su tamaño.
  const percent = (s: Segment) => {
    const share = (s.bytes / Math.max(capacity, 1)) * 100;
    return s.bytes > 0 && share < 0.05 ? `< ${number(0.1, 1)} %` : `${number(share, 1)} %`;
  };
  const barStyle = ribStyle(capacity);
  const free = byKey.get('free')?.bytes ?? 0;
  const used = Math.max(0, capacity - free);
  // Lo analizado puede pasar de lo usado: hay archivos que comparten espacio.
  const extra = ordered.reduce((sum, s) => (s.key === 'free' ? sum : sum + s.bytes), 0) - used;
  const dim = (key: SegmentKey) => (active !== null && active !== key ? 'true' : 'false');

  return (
    <section className="stow" aria-labelledby="stow-title">
      <h2 id="stow-title" className="visually-hidden">
        {t('summary.barTitle')}
      </h2>
      <StowScale capacity={capacity} />
      <div
        ref={barRef}
        className="stow-bar"
        data-tour="summary-bar"
        role="group"
        aria-label={t('summary.barTitle')}
        data-enter={animate ? 'true' : undefined}
        style={barStyle}
        onMouseLeave={() => setActive(null)}
      >
        {shown.map((s, i) => {
          const label = s.key !== 'free' && s.fraction * barWidth >= LABEL_MIN_PX && (
            <span className="stow-seg-label" aria-hidden="true">
              {t(LABEL[s.key])}
            </span>
          );
          return (
            <div
              key={s.key}
              className="stow-seg"
              data-category={s.key}
              data-dim={dim(s.key)}
              style={{ flexGrow: s.fraction * GROW, '--i': i } as CSSProperties}
              title={`${t(LABEL[s.key])}: ${bytes(s.bytes)}`}
              onMouseEnter={() => setActive(s.key)}
            >
              {label}
            </div>
          );
        })}
      </div>
      <p className="stow-foot">
        <span>
          <b className="num">{bytes(used)}</b>{' '}
          <span className="stow-muted">{t('summary.usedOf', { total: bytes(capacity) })}</span>
        </span>
        <button
          type="button"
          className="btn-ghost btn-sm stow-table-toggle"
          aria-pressed={asTable}
          onClick={() => setAsTable((v) => !v)}
        >
          {asTable ? t('summary.hideTable') : t('summary.viewAsTable')}
        </button>
        <span>
          <b className="num">{bytes(free)}</b>{' '}
          <span className="stow-muted">
            {asOf === undefined ? t('summary.freeWord') : t('summary.freeOn', { date: asOf })}
          </span>
        </span>
      </p>
      {extra > used * EXTRA_SHARE && (
        <p className="stow-note">
          {t('summary.gapExtra', { size: bytes(extra) })}
          {onLearnMore !== undefined && (
            <>
              {' '}
              <button type="button" className="link-btn" onClick={onLearnMore}>
                {t('summary.learnMore')}
              </button>
            </>
          )}
        </p>
      )}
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
                <td className="num">{percent(s)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <ul className="stow-legend">
          {ordered
            .filter((s) => s.bytes > 0 || s.key === 'free')
            .map((s) => (
              <li key={s.key}>
                <button
                  type="button"
                  className="stow-legend-item"
                  data-tour="summary-legend"
                  data-on={active === s.key ? 'true' : 'false'}
                  onMouseEnter={() => setActive(s.key)}
                  onMouseLeave={() => setActive(null)}
                  onFocus={() => setActive(s.key)}
                  onBlur={() => setActive(null)}
                >
                  <span className="swatch" data-category={s.key} aria-hidden="true" />
                  <span className="stow-legend-name">{t(LABEL[s.key])}</span>
                  <span className="stow-legend-value">{bytes(s.bytes)}</span>
                  <span className="stow-legend-pct">{percent(s)}</span>
                </button>
                {s.key === 'unaccounted' && onElevated !== undefined && (
                  <button type="button" className="link-btn stow-more" onClick={onElevated}>
                    {t('summary.elevatedMore')}
                  </button>
                )}
              </li>
            ))}
        </ul>
      )}
    </section>
  );
}

/** Barra vacía de un disco sin analizar: la escala y el canal, y lo que ya se sabe (usado y libre). */
export function StowEmpty({ capacity, free }: { capacity: number; free: number }) {
  const { t, bytes } = useI18n();
  const used = Math.max(0, capacity - free);
  return (
    <section className="stow" aria-labelledby="stow-empty-title">
      <h2 id="stow-empty-title" className="visually-hidden">
        {t('summary.barTitle')}
      </h2>
      <StowScale capacity={capacity} />
      <div
        className="stow-bar"
        data-empty="true"
        role="img"
        aria-label={t('summary.emptyTitle')}
        style={ribStyle(capacity)}
      />
      <p className="stow-foot">
        <span>
          <b className="num">{bytes(used)}</b>{' '}
          <span className="stow-muted">{t('summary.usedOf', { total: bytes(capacity) })}</span>
        </span>
        <span>
          <b className="num">{bytes(free)}</b>{' '}
          <span className="stow-muted">{t('summary.freeWord')}</span>
        </span>
      </p>
    </section>
  );
}
