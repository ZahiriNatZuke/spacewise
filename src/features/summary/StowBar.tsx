import { useEffect, useRef, useState, type CSSProperties, type RefObject } from 'react';

import { useI18n, type MessageKey } from '../../i18n';
import { COLOR_CATEGORIES, SEGMENT_ORDER, type Segment, type SegmentKey } from './model';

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

/**
 * La barra salió de la vista por arriba (se desplazó hacia abajo más allá de ella). Sin
 * IntersectionObserver, nunca.
 */
function usePinned(ref: RefObject<HTMLElement | null>, enabled: boolean): boolean {
  const [pinned, setPinned] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!enabled || el === null || typeof IntersectionObserver === 'undefined') {
      setPinned(false);
      return;
    }
    const observer = new IntersectionObserver((entries) => {
      const entry = entries[entries.length - 1];
      if (entry === undefined) return;
      setPinned(
        !entry.isIntersecting && entry.boundingClientRect.top < (entry.rootBounds?.top ?? 0),
      );
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref, enabled]);
  return pinned;
}

interface StowBarProps {
  segments: Segment[];
  capacity: number;
  /** Categoría señalada (barra, leyenda o filas); el resto baja al 35 %. Sin esto, la barra lo lleva sola. */
  active?: SegmentKey | null;
  onActive?: (key: SegmentKey | null) => void;
  /** Animación de estiba: los segmentos entran de izquierda a derecha y las costillas al final. */
  animate?: boolean;
  /** Categoría elegida con un clic (filtra la lista de abajo); `null` si ninguna. */
  filter?: SegmentKey | null;
  /** Clic en una categoría con color: la elige, o la suelta si ya estaba elegida. */
  onFilter?: (key: SegmentKey | null) => void;
  /**
   * Copia fina de la barra fijada arriba del área de desplazamiento cuando la barra sale de la vista
   * por arriba (REQ-102). Solo donde debajo hay una lista larga que se recorre.
   */
  pin?: boolean;
}

/** Solo las categorías con color filtran la lista: «Libre» y «no contabilizado» no tienen filas. */
function filterable(key: SegmentKey): boolean {
  return (COLOR_CATEGORIES as readonly SegmentKey[]).includes(key);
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
  filter = null,
  onFilter,
  pin = false,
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
  const pinned = usePinned(barRef, pin);
  const byKey = new Map(segments.map((s) => [s.key, s]));
  const ordered = SEGMENT_ORDER.map(
    (key): Segment => byKey.get(key) ?? { key, bytes: 0, fraction: 0 },
  );
  const shown = ordered.filter((s) => s.bytes > 0);
  const percent = (fraction: number) => `${number(fraction * 100, 1)} %`;
  const barStyle = ribStyle(capacity);
  const free = byKey.get('free')?.bytes ?? 0;
  const used = Math.max(0, capacity - free);
  const dim = (key: SegmentKey) => (active !== null && active !== key ? 'true' : 'false');
  const canFilter = (key: SegmentKey) => onFilter !== undefined && filterable(key);
  const pick = (key: SegmentKey) => onFilter?.(filter === key ? null : key);

  return (
    <>
      {pin && (
        // Solo para el ratón y la vista: la barra de verdad sigue con la semántica (aria-hidden).
        <div className="stow-pin" data-on={pinned ? 'true' : 'false'} aria-hidden="true">
          <div className="stow-pin-inner">
            <div className="stow-pin-bar" onMouseLeave={() => setActive(null)}>
              {shown.map((s) => (
                <div
                  key={s.key}
                  className="stow-seg"
                  data-category={s.key}
                  data-dim={dim(s.key)}
                  data-filter={filter === s.key ? 'true' : undefined}
                  style={{ flexGrow: s.fraction * GROW }}
                  title={`${t(LABEL[s.key])}: ${bytes(s.bytes)}`}
                  onMouseEnter={() => setActive(s.key)}
                />
              ))}
            </div>
          </div>
        </div>
      )}
      <section className="stow" aria-labelledby="stow-title">
        <h2 id="stow-title" className="visually-hidden">
          {t('summary.barTitle')}
        </h2>
        <StowScale capacity={capacity} />
        <div
          ref={barRef}
          className="stow-bar"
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
            const common = {
              className: 'stow-seg',
              'data-category': s.key,
              'data-dim': dim(s.key),
              style: { flexGrow: s.fraction * GROW, '--i': i } as CSSProperties,
              title: `${t(LABEL[s.key])}: ${bytes(s.bytes)}`,
              onMouseEnter: () => setActive(s.key),
            };
            // Con el ratón, un clic en el segmento filtra; con el teclado se usa la leyenda (mismos
            // botones), así que el segmento no entra en el orden de tabulación.
            return canFilter(s.key) ? (
              <button
                key={s.key}
                type="button"
                tabIndex={-1}
                aria-pressed={filter === s.key}
                data-filter={filter === s.key ? 'true' : undefined}
                onClick={() => pick(s.key)}
                {...common}
              >
                {label}
              </button>
            ) : (
              <div key={s.key} {...common}>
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
            {t('summary.viewAsTable')}
          </button>
          <span>
            <b className="num">{bytes(free)}</b>{' '}
            <span className="stow-muted">{t('summary.freeWord')}</span>
          </span>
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
            {ordered
              .filter((s) => s.bytes > 0 || s.key === 'free')
              .map((s) => (
                <li key={s.key}>
                  <button
                    type="button"
                    className="stow-legend-item"
                    data-on={active === s.key ? 'true' : 'false'}
                    data-filter={filter === s.key ? 'true' : undefined}
                    aria-pressed={canFilter(s.key) ? filter === s.key : undefined}
                    title={canFilter(s.key) ? t('summary.filterHint') : undefined}
                    onClick={canFilter(s.key) ? () => pick(s.key) : undefined}
                    onMouseEnter={() => setActive(s.key)}
                    onMouseLeave={() => setActive(null)}
                    onFocus={() => setActive(s.key)}
                    onBlur={() => setActive(null)}
                  >
                    <span className="swatch" data-category={s.key} aria-hidden="true" />
                    <span className="stow-legend-name">{t(LABEL[s.key])}</span>
                    <span className="stow-legend-value">{bytes(s.bytes)}</span>
                    <span className="stow-legend-pct">{percent(s.fraction)}</span>
                  </button>
                </li>
              ))}
          </ul>
        )}
      </section>
    </>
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
