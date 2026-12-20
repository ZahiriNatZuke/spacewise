import { useState } from 'react';

import { useI18n } from '../../i18n';
import type { HistoryRun } from './history-model';
import { niceTicks, runColumns, share, type RunColumn } from './run-summary';

/** Hasta este número de columnas cabe la fecha debajo de cada una. */
const DATED = 8;

/** Todas las limpiezas de un vistazo: una columna por limpieza. Pulsarla la abre en la lista. */
export function CleanupsChart({
  runs,
  opened,
  more = false,
  onOpen,
}: {
  runs: readonly HistoryRun[];
  opened: ReadonlySet<string>;
  /** Hay limpiezas más antiguas sin cargar. */
  more?: boolean;
  onOpen: (key: string) => void;
}) {
  const { t, lang, bytes, date, dateTime } = useI18n();
  const [pointed, setPointed] = useState<string | null>(null);
  const columns = runColumns(runs);
  const max = Math.max(0, ...columns.map((c) => c.freed + c.recycled));
  if (columns.length < 2 || max === 0) return null;

  const when = ({ run }: RunColumn) =>
    run.time === null ? t('history.dayUnknown') : run.day ? date(run.time) : dateTime(run.time);
  const what = (column: RunColumn) => {
    const parts = [
      column.freed > 0 ? t('history.chart.freed', { size: bytes(column.freed) }) : null,
      column.recycled > 0 ? t('history.fact.recycled', { size: bytes(column.recycled) }) : null,
    ].filter((part) => part !== null);
    return parts.length > 0 ? parts.join(' · ') : t('history.chart.nothing');
  };
  const now = columns.find((c) => c.run.key === pointed);
  const ticks = niceTicks(max);
  const top = ticks[ticks.length - 1]!;
  const dated = columns.length <= DATED;
  const first = columns[0]!;
  const last = columns[columns.length - 1]!;
  const day = (column: RunColumn) =>
    column.run.time === null ? t('history.dayUnknown') : date(column.run.time);

  const shortDay = ({ run }: RunColumn) =>
    run.time === null
      ? '—'
      : new Intl.DateTimeFormat(lang, { day: 'numeric', month: 'short' }).format(run.time);

  return (
    <figure className="runs-chart">
      <figcaption>
        <span className="runs-readout num">
          {now === undefined
            ? t(more ? 'history.chart.introLatest' : 'history.chart.intro', {
                count: columns.length,
              })
            : `${when(now)}: ${what(now)}`}
        </span>
        <span className="runs-legend">
          <i data-part="freed" aria-hidden="true" />
          <span>{t('history.chart.legendFreed')}</span>
          <i data-part="recycled" aria-hidden="true" />
          <span>{t('history.chart.legendRecycled')}</span>
        </span>
      </figcaption>
      <div className="runs-plot">
        <div className="runs-grid num" aria-hidden="true">
          {ticks.map((tick) => (
            <span key={tick} style={{ insetBlockEnd: `${(tick / top) * 100}%` }}>
              {tick === 0 ? '0' : bytes(tick)}
            </span>
          ))}
        </div>
        <div className="runs-columns" onPointerLeave={() => setPointed(null)}>
          {columns.map((column) => (
            <button
              key={column.run.key}
              type="button"
              data-tour="history-run"
              aria-label={`${when(column)}: ${what(column)}`}
              aria-pressed={opened.has(column.run.key)}
              onPointerEnter={() => setPointed(column.run.key)}
              onFocus={() => setPointed(column.run.key)}
              onBlur={() => setPointed(null)}
              onClick={() => onOpen(column.run.key)}
            >
              <i
                data-part="recycled"
                style={{ blockSize: `${share(column.recycled, top)}%` }}
                aria-hidden="true"
              />
              <i
                data-part="freed"
                style={{ blockSize: `${share(column.freed, top)}%` }}
                aria-hidden="true"
              />
            </button>
          ))}
        </div>
      </div>
      <div className="runs-axis num" data-dated={dated || undefined} aria-hidden="true">
        {(dated ? columns : [first, last]).map((column) => (
          <span key={column.run.key}>{dated ? shortDay(column) : day(column)}</span>
        ))}
      </div>
    </figure>
  );
}
