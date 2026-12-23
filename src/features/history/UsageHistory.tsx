import { useRef, useState, type KeyboardEvent } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import type { IpcApi, VolumeHistoryDto } from '../../ipc/types';
import { CHART, dailyPoints, plotUsage } from './usage-model';
import { useScanHistory } from './useScanHistory';

interface UsageHistoryProps {
  api: IpcApi;
  /** Solo este disco; `null`, todos. */
  letter: string | null;
}

/**
 * Cuánto se ha llenado cada disco (REQ-086), con un punto por día. Qué carpetas cambiaron se dice en
 * Resumen (`DiskChanges`).
 */
export function UsageHistory({ api, letter }: UsageHistoryProps) {
  const { t } = useI18n();
  const { history, failed, retry } = useScanHistory(api);
  const volumes = history?.volumes.filter((v) => letter === null || v.letter === letter) ?? [];
  return (
    <>
      {failed && (
        <StateMessage
          kind="error"
          title={t('history.usage.error')}
          action={{ label: t('state.retry'), onClick: retry }}
        />
      )}
      {!failed && history === null && (
        <StateMessage kind="loading" title={t('history.usage.loading')} />
      )}
      {history !== null && volumes.length === 0 && (
        <section className="history-block" aria-labelledby="usage-heading">
          <h2 id="usage-heading">{t('history.usage.heading')}</h2>
          <p className="history-note">{t('history.usage.empty')}</p>
        </section>
      )}
      {volumes.map((volume) => (
        <VolumeUsage key={volume.letter} volume={volume} named={letter === null} />
      ))}
    </>
  );
}

function VolumeUsage({
  volume,
  named,
}: {
  volume: VolumeHistoryDto;
  /** Hay más de un disco a la vista: cada título dice el suyo. */
  named: boolean;
}) {
  const { t, bytes, date } = useI18n();
  const [asTable, setAsTable] = useState(false);
  const daily = { ...volume, points: dailyPoints(volume.points) };
  const latest = daily.points.at(-1);
  const id = `usage-${volume.letter}`;
  const of = named ? ` (${volume.letter}:)` : '';
  return (
    <>
      <section className="history-block" aria-labelledby={id}>
        <div className="usage-head">
          <h2 id={id}>{`${t('history.usage.heading')}${of}`}</h2>
          {latest !== undefined && (
            <button
              type="button"
              className="link-btn"
              aria-pressed={asTable}
              onClick={() => setAsTable(!asTable)}
            >
              {asTable ? t('history.usage.asChart') : t('history.usage.asTable')}
            </button>
          )}
        </div>
        {volume.unreadable === true && (
          <p className="history-note" role="status">
            {t('history.usage.unreadable')}
          </p>
        )}
        {latest !== undefined && (
          <>
            <p className="history-note">
              {`${t('history.usage.intro')} ${t('history.usage.usedOf', {
                date: date(latest.taken_at_ms),
                used: bytes(latest.used),
                capacity: bytes(latest.capacity),
              })}`}
            </p>
            {asTable ? <UsageTable volume={daily} /> : <UsageChart volume={daily} />}
          </>
        )}
      </section>
    </>
  );
}

function UsageTable({ volume }: { volume: VolumeHistoryDto }) {
  const { t, bytes, dateTime } = useI18n();
  return (
    <table className="usage-table">
      <caption className="visually-hidden">
        {t('history.usage.chartLabel', { letter: volume.letter })}
      </caption>
      <thead>
        <tr>
          <th scope="col">{t('history.usage.col.date')}</th>
          <th scope="col" className="history-r">
            {t('history.usage.col.used')}
          </th>
          <th scope="col" className="history-r">
            {t('history.usage.col.capacity')}
          </th>
        </tr>
      </thead>
      <tbody>
        {[...volume.points].reverse().map((p) => (
          <tr key={p.taken_at_ms}>
            <td className="num">{dateTime(p.taken_at_ms)}</td>
            <td className="num history-r">{bytes(p.used)}</td>
            <td className="num history-r">{bytes(p.capacity)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Área de una sola serie sobre un eje de 0 a la capacidad del disco. */
function UsageChart({ volume }: { volume: VolumeHistoryDto }) {
  const { t, bytes, date, dateTime } = useI18n();
  const [active, setActive] = useState<number | null>(null);
  const plot = plotUsage(volume.points);
  const last = plot.points.at(-1);
  const first = plot.points[0];
  const shown = active === null ? undefined : plot.points[active];
  // The chart is one Tab stop, walked with the arrows; it starts on today's point (REQ-049).
  const [chosen, setChosen] = useState<number | null>(null);
  const stop = Math.min(chosen ?? plot.points.length - 1, plot.points.length - 1);
  const dots = useRef<(SVGCircleElement | null)[]>([]);
  const walk = (event: KeyboardEvent, from: number) => {
    const max = plot.points.length - 1;
    const to =
      event.key === 'ArrowLeft'
        ? from - 1
        : event.key === 'ArrowRight'
          ? from + 1
          : event.key === 'Home'
            ? 0
            : event.key === 'End'
              ? max
              : null;
    if (to === null) return;
    event.preventDefault();
    dots.current[Math.max(0, Math.min(to, max))]?.focus();
  };
  return (
    <div className="usage-chart">
      <svg
        viewBox={`0 0 ${CHART.width} ${CHART.height}`}
        role="group"
        aria-label={t('history.usage.chartLabel', { letter: volume.letter })}
        onMouseLeave={() => setActive(null)}
      >
        {plot.ticks.map((tick) => (
          <g key={tick.value}>
            <line
              className={tick.value === plot.capacity ? 'usage-capacity' : 'usage-grid-line'}
              x1={CHART.left}
              x2={CHART.width - CHART.right}
              y1={tick.y}
              y2={tick.y}
            />
            <text className="usage-axis" x={CHART.left - 8} y={tick.y} textAnchor="end">
              {bytes(tick.value)}
            </text>
          </g>
        ))}
        {first !== undefined && (
          <text className="usage-axis" x={first.x} y={CHART.height - 6} textAnchor="start">
            {date(first.point.taken_at_ms)}
          </text>
        )}
        {last !== undefined && last !== first && (
          <text className="usage-axis" x={last.x} y={CHART.height - 6} textAnchor="end">
            {date(last.point.taken_at_ms)}
          </text>
        )}
        {shown !== undefined && (
          <line
            className="usage-crosshair"
            x1={shown.x}
            x2={shown.x}
            y1={CHART.top}
            y2={CHART.height - CHART.bottom}
          />
        )}
        {plot.points.length > 1 && <path className="usage-area" d={plot.area} />}
        <path className="usage-line" d={plot.path} />
        {plot.points.map((p, i) => (
          <g key={p.point.taken_at_ms + i}>
            <circle className="usage-dot" cx={p.x} cy={p.y} r={4} data-active={active === i} />
            <circle
              className="usage-hit"
              cx={p.x}
              cy={p.y}
              r={12}
              ref={(element) => {
                dots.current[i] = element;
              }}
              tabIndex={i === stop ? 0 : -1}
              role="img"
              aria-label={t('history.usage.point', {
                date: dateTime(p.point.taken_at_ms),
                used: bytes(p.point.used),
              })}
              onMouseEnter={() => setActive(i)}
              onFocus={() => {
                setActive(i);
                setChosen(i);
              }}
              onKeyDown={(event) => walk(event, i)}
              onBlur={() => setActive(null)}
            />
          </g>
        ))}
        {last !== undefined && (
          <text className="usage-value" x={last.x + 10} y={last.y} dominantBaseline="middle">
            {bytes(last.point.used)}
          </text>
        )}
      </svg>
      {shown !== undefined && (
        <div
          className="usage-tip"
          role="status"
          aria-live="polite"
          style={{
            left: `clamp(var(--size-tip-half), ${(shown.x / CHART.width) * 100}%, 100% - var(--size-tip-half))`,
          }}
        >
          <span>{dateTime(shown.point.taken_at_ms)}</span>
          <strong className="num">
            {t('history.usage.tip', {
              used: bytes(shown.point.used),
              capacity: bytes(shown.point.capacity),
            })}
          </strong>
        </div>
      )}
    </div>
  );
}
