import { useState } from 'react';

import { useI18n } from '../../i18n';
import type { HistoryRun } from './history-model';
import { runColumns, share, type RunColumn } from './run-summary';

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
  const { t, bytes, number, date, dateTime } = useI18n();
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
  const first = columns[0]!;
  const last = columns[columns.length - 1]!;
  const day = (column: RunColumn) =>
    column.run.time === null ? t('history.dayUnknown') : date(column.run.time);

  return (
    <figure className="runs-chart">
      <figcaption>
        <span className="runs-readout num">
          {now === undefined
            ? t(more ? 'history.chart.introLatest' : 'history.chart.intro', {
                count: number(columns.length),
              })
            : `${when(now)}: ${what(now)}`}
        </span>
        <span className="runs-legend">
          <i data-part="freed" aria-hidden="true" />
          {t('history.chart.legendFreed')}
          <i data-part="recycled" aria-hidden="true" />
          {t('history.chart.legendRecycled')}
        </span>
      </figcaption>
      <div className="runs-plot">
        <span className="runs-max num" aria-hidden="true">
          {bytes(max)}
        </span>
        <div className="runs-columns" onPointerLeave={() => setPointed(null)}>
          {columns.map((column) => (
            <button
              key={column.run.key}
              type="button"
              aria-label={`${when(column)}: ${what(column)}`}
              aria-pressed={opened.has(column.run.key)}
              onPointerEnter={() => setPointed(column.run.key)}
              onFocus={() => setPointed(column.run.key)}
              onBlur={() => setPointed(null)}
              onClick={() => onOpen(column.run.key)}
            >
              <i
                data-part="recycled"
                style={{ blockSize: `${share(column.recycled, max)}%` }}
                aria-hidden="true"
              />
              <i
                data-part="freed"
                style={{ blockSize: `${share(column.freed, max)}%` }}
                aria-hidden="true"
              />
            </button>
          ))}
        </div>
      </div>
      <div className="runs-axis num" aria-hidden="true">
        <span>{day(first)}</span>
        <span>{day(last)}</span>
      </div>
    </figure>
  );
}
