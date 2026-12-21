import { useEffect, useState } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import type { FolderDeltaDto, IpcApi, ScanHistoryDto, VolumeHistoryDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { CHART, dailyPoints, plotUsage, signedDelta } from './usage-model';

/** Separador de rutas de Windows. */
const SEP = String.fromCharCode(92);

/** Una carpeta del análisis en memoria, con las que la contienen desde la raíz del disco. */
export interface FolderGoal {
  scanId: number;
  letter: string;
  folders: readonly { id: number; name: string }[];
}

interface UsageHistoryProps {
  api: IpcApi;
  /** Solo este disco; `null`, todos. */
  letter: string | null;
  /** Análisis que Explorar puede enseñar ahora; los enlaces son solo de él. */
  mapId: number | null;
  onOpenFolder?: (goal: FolderGoal) => void;
}

/**
 * Cuánto se ha llenado cada disco (REQ-086), con un punto por día, y las carpetas que más cambiaron
 * desde el análisis anterior, que llevan al mapa si siguen en él (REQ-025).
 */
export function UsageHistory({ api, letter, mapId, onOpenFolder }: UsageHistoryProps) {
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

  const volumes = history?.volumes.filter((v) => letter === null || v.letter === letter) ?? [];
  return (
    <>
      {failed && <StateMessage kind="error" title={t('history.usage.error')} />}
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
        <VolumeUsage
          key={volume.letter}
          volume={volume}
          named={letter === null}
          onOpenFolder={
            volume.scan_id !== undefined && volume.scan_id === mapId ? onOpenFolder : undefined
          }
        />
      ))}
    </>
  );
}

function VolumeUsage({
  volume,
  named,
  onOpenFolder,
}: {
  volume: VolumeHistoryDto;
  /** Hay más de un disco a la vista: cada título dice el suyo. */
  named: boolean;
  onOpenFolder?: (goal: FolderGoal) => void;
}) {
  const { t, bytes, date } = useI18n();
  const [asTable, setAsTable] = useState(false);
  const daily = { ...volume, points: dailyPoints(volume.points) };
  const latest = daily.points.at(-1);
  const id = `usage-${volume.letter}`;
  const of = named ? ` (${volume.letter}:)` : '';
  const changes = [...(volume.growth?.grew ?? []), ...(volume.growth?.shrank ?? [])];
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
        {volume.points.length === 1 && <p className="history-note">{t('history.usage.onlyOne')}</p>}
      </section>
      {volume.growth !== undefined && (
        <section className="history-block" aria-labelledby={`${id}-changes`}>
          <h2 id={`${id}-changes`}>{`${t('history.usage.changes')}${of}`}</h2>
          <p className="history-note">
            {[
              t('history.usage.since', { date: date(volume.growth.from_ms) }),
              changes.length === 0 ? t('history.usage.noChange') : null,
              onOpenFolder !== undefined && changes.some((c) => c.nodes !== undefined)
                ? t('history.usage.hint')
                : null,
            ]
              .filter((part) => part !== null)
              .join(' ')}
          </p>
          {changes.length > 0 && (
            <ul className="usage-deltas">
              {changes.map((change) => (
                <Delta
                  key={change.path}
                  change={change}
                  volume={volume}
                  onOpenFolder={onOpenFolder}
                />
              ))}
            </ul>
          )}
        </section>
      )}
    </>
  );
}

function Delta({
  change,
  volume,
  onOpenFolder,
}: {
  change: FolderDeltaDto;
  volume: VolumeHistoryDto;
  onOpenFolder?: (goal: FolderGoal) => void;
}) {
  const { t, bytes } = useI18n();
  const delta = signedDelta(change.before, change.after);
  const path = `${volume.letter}:${SEP}${change.path}`;
  const names = change.path.split(SEP);
  const { nodes } = change;
  const scanId = volume.scan_id;
  const goal =
    onOpenFolder !== undefined && scanId !== undefined && nodes?.length === names.length
      ? {
          scanId,
          letter: volume.letter,
          folders: nodes.map((id, i) => ({ id, name: names[i] ?? '' })),
        }
      : null;
  return (
    <li>
      {goal !== null ? (
        <button type="button" className="link-btn usage-path" onClick={() => onOpenFolder?.(goal)}>
          <UntrustedText value={path} />
        </button>
      ) : (
        <span className="usage-path">
          <UntrustedText value={path} selectable />
          {onOpenFolder !== undefined && (
            <span className="usage-gone">{` · ${t('history.usage.gone')}`}</span>
          )}
        </span>
      )}
      <span className="num usage-sub">
        {t('history.usage.fromTo', {
          before: bytes(change.before),
          after: bytes(change.after),
        })}
      </span>
      <span className="num usage-delta" data-dir={delta.sign === '+' ? 'up' : 'down'}>
        {`${delta.sign}${bytes(delta.size)}`}
      </span>
    </li>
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
