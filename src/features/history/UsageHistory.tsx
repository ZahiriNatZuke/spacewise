import { useEffect, useState } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import type { FolderDeltaDto, IpcApi, ScanHistoryDto, VolumeHistoryDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { CHART, plotUsage, signedDelta } from './usage-model';

interface UsageHistoryProps {
  api: IpcApi;
}

/**
 * Espacio usado por unidad a lo largo de los escaneos (REQ-086): un gráfico pequeño por unidad
 * (una sola serie, sin leyenda) y, del último escaneo, las carpetas que más crecieron y menguaron.
 */
export function UsageHistory({ api }: UsageHistoryProps) {
  const { t } = useI18n();
  const [history, setHistory] = useState<ScanHistoryDto | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    const unlisten: (() => void)[] = [];
    const read = () => {
      api.getScanHistory().then(
        (value) => {
          if (!alive) return;
          setHistory(value);
          setFailed(false);
        },
        () => {
          if (alive) setFailed(true);
        },
      );
    };
    read();
    // El extracto de un escaneo se escribe en segundo plano, después de avisar del fin: se relee
    // cuando `scan://saved` dice que ya está.
    try {
      void api
        .onScanSaved(() => {
          if (alive) read();
        })
        .then(
          (fn) => (alive ? unlisten.push(fn) : fn()),
          () => undefined,
        );
    } catch {
      // Sin el evento, el historial se relee al volver a la vista.
    }
    return () => {
      alive = false;
      unlisten.forEach((fn) => fn());
    };
  }, [api]);

  return (
    <section className="usage" aria-labelledby="usage-heading">
      <h2 id="usage-heading" className="usage-heading">
        {t('history.usage.heading')}
      </h2>
      <p className="usage-intro">{t('history.usage.intro')}</p>
      {failed && <StateMessage kind="error" title={t('history.usage.error')} />}
      {!failed && history === null && (
        <StateMessage kind="loading" title={t('history.usage.loading')} />
      )}
      {history !== null && history.volumes.length === 0 && (
        <StateMessage title={t('history.usage.empty')} />
      )}
      {history !== null && history.volumes.length > 0 && (
        <div className="usage-grid">
          {history.volumes.map((volume) => (
            <VolumeCard key={volume.letter} volume={volume} />
          ))}
        </div>
      )}
    </section>
  );
}

function VolumeCard({ volume }: { volume: VolumeHistoryDto }) {
  const { t, bytes, date } = useI18n();
  const [asTable, setAsTable] = useState(false);
  const latest = volume.points.at(-1);
  const title = t('history.usage.drive', { letter: volume.letter });
  return (
    <article className="usage-card" aria-label={title}>
      <header className="usage-card-head">
        <h3>{title}</h3>
        {latest !== undefined && (
          <p className="num">
            {t('history.usage.usedOf', {
              used: bytes(latest.used),
              capacity: bytes(latest.capacity),
            })}
          </p>
        )}
        {volume.points.length > 0 && (
          <button
            type="button"
            className="btn-ghost"
            aria-pressed={asTable}
            onClick={() => setAsTable(!asTable)}
          >
            {asTable ? t('history.usage.asChart') : t('history.usage.asTable')}
          </button>
        )}
      </header>
      {volume.unreadable === true && (
        <p className="usage-note" role="status">
          {t('history.usage.unreadable')}
        </p>
      )}
      {volume.points.length > 0 &&
        (asTable ? <UsageTable volume={volume} /> : <UsageChart volume={volume} />)}
      {volume.points.length === 1 && <p className="usage-note">{t('history.usage.onlyOne')}</p>}
      {volume.growth !== undefined && (
        <div className="usage-growth">
          <h4>{t('history.usage.since', { date: date(volume.growth.from_ms) })}</h4>
          {volume.growth.grew.length === 0 && volume.growth.shrank.length === 0 ? (
            <p className="usage-note">{t('history.usage.noChange')}</p>
          ) : (
            <div className="usage-growth-cols">
              <DeltaList title={t('history.usage.grew')} items={volume.growth.grew} />
              <DeltaList title={t('history.usage.shrank')} items={volume.growth.shrank} />
            </div>
          )}
        </div>
      )}
    </article>
  );
}

function DeltaList({ title, items }: { title: string; items: FolderDeltaDto[] }) {
  const { t, bytes } = useI18n();
  return (
    <div>
      <h5>{title}</h5>
      {items.length === 0 ? (
        <p className="usage-note">{t('history.usage.none')}</p>
      ) : (
        <ol className="usage-deltas">
          {items.map((item) => {
            const delta = signedDelta(item.before, item.after);
            return (
              <li key={item.path}>
                <UntrustedText value={item.path} className="usage-path" />
                <span className="num usage-delta">{`${delta.sign}${bytes(delta.size)}`}</span>
                <span className="num usage-sub">
                  {t('history.usage.fromTo', {
                    before: bytes(item.before),
                    after: bytes(item.after),
                  })}
                </span>
              </li>
            );
          })}
        </ol>
      )}
    </div>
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

/** Línea de una sola serie en tinta (el color queda para las categorías), eje de 0 a capacidad. */
function UsageChart({ volume }: { volume: VolumeHistoryDto }) {
  const { t, bytes, date, dateTime } = useI18n();
  const [active, setActive] = useState<number | null>(null);
  const plot = plotUsage(volume.points);
  const last = plot.points.at(-1);
  const first = plot.points[0];
  const shown = active === null ? undefined : plot.points[active];
  return (
    <div className="usage-chart">
      <svg
        viewBox={`0 0 ${CHART.width} ${CHART.height}`}
        role="img"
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
        <path className="usage-line" d={plot.path} />
        {plot.points.map((p, i) => (
          <g key={p.point.taken_at_ms + i}>
            <circle className="usage-dot" cx={p.x} cy={p.y} r={4} data-active={active === i} />
            <circle
              className="usage-hit"
              cx={p.x}
              cy={p.y}
              r={12}
              tabIndex={0}
              role="button"
              aria-label={t('history.usage.point', {
                date: dateTime(p.point.taken_at_ms),
                used: bytes(p.point.used),
              })}
              onMouseEnter={() => setActive(i)}
              onFocus={() => setActive(i)}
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
          style={{ left: `${(shown.x / CHART.width) * 100}%` }}
        >
          <span>{dateTime(shown.point.taken_at_ms)}</span>
          <strong className="num">
            {t('history.usage.usedOf', {
              used: bytes(shown.point.used),
              capacity: bytes(shown.point.capacity),
            })}
          </strong>
        </div>
      )}
    </div>
  );
}
