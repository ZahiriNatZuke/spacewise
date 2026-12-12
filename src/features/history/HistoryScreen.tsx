import { Fragment, useEffect, useMemo, useState } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import type { IpcApi, OplogPage } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { RESULT_LABEL } from '../cleanup/cleanup-model';
import { RULES, ruleName } from '../rule-name';
import { groupByDay, groupHistory, type Destination, type HistoryEntry } from './history-model';
import { UsageHistory } from './UsageHistory';
import './history.css';

const PAGE = 100;

const DEST_LABEL: Record<Destination, MessageKey> = {
  recycle: 'history.dest.recycle',
  permanent: 'history.dest.permanent',
  tool: 'history.dest.tool',
  bin: 'history.dest.bin',
  cloud: 'history.dest.cloud',
  note: 'history.dest.note',
};

interface HistoryScreenProps {
  api: IpcApi;
  /** Escaneo actual, si hay: sirve para poner nombre a reglas que la app no trae de serie. */
  scanId: number | null;
}

/** Historial de limpiezas: el registro de operaciones, legible y con el detalle de cada elemento. */
export function HistoryScreen({ api, scanId }: HistoryScreenProps) {
  const { t, lang, bytes, date, dateTime } = useI18n();
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<OplogPage | null>(null);
  const [failed, setFailed] = useState(false);
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [exportMessage, setExportMessage] = useState<string | null>(null);
  const [names, setNames] = useState<ReadonlyMap<string, { es: string; en: string }>>(new Map());

  useEffect(() => {
    let alive = true;
    api.getOplog(offset, PAGE).then(
      (value) => {
        if (alive) {
          setPage(value);
          setFailed(false);
          setOpen(new Set());
        }
      },
      () => {
        if (alive) setFailed(true);
      },
    );
    return () => {
      alive = false;
    };
  }, [api, offset]);

  // Los nombres de las reglas salen del último escaneo; sin él, de los nombres de serie.
  useEffect(() => {
    if (scanId === null) return;
    let alive = true;
    api.getRecommendations(scanId, 0, 500).then(
      (recommendations) => {
        if (!alive) return;
        const found = new Map<string, { es: string; en: string }>();
        for (const c of recommendations.items) {
          if (c.name_es !== undefined && c.name_en !== undefined) {
            found.set(c.rule_id, { es: c.name_es, en: c.name_en });
          }
        }
        setNames(found);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, scanId]);

  const entries = useMemo(
    () => (page === null ? [] : groupHistory(page.items, page.offset)),
    [page],
  );
  const days = useMemo(() => groupByDay(entries), [entries]);

  const nameOf = (entry: HistoryEntry): string | null => {
    if (entry.ruleId === null) return null;
    const known = names.get(entry.ruleId);
    if (known !== undefined) return known[lang];
    if (RULES[entry.ruleId] === undefined) return null;
    return ruleName({ rule_id: entry.ruleId }, lang, t);
  };

  const toggle = (key: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  const exportLog = async () => {
    try {
      const done = await api.exportOplog();
      setExportMessage(
        done.exported ? t('history.exported', { lines: done.lines }) : t('history.exportCancelled'),
      );
    } catch (error) {
      setExportMessage(error instanceof Error ? error.message : String(error));
    }
  };

  const title = (entry: HistoryEntry) => {
    if (entry.destination === 'bin') return t('history.what.bin');
    if (entry.destination === 'cloud') return t('history.what.cloud');
    if (entry.destination === 'note') return t('history.what.note');
    return nameOf(entry) ?? t('history.unknownRule');
  };

  return (
    <section className="history" aria-label={t('view.historyTitle')}>
      <UsageHistory api={api} />
      <header className="history-head">
        <h2 className="usage-heading">{t('history.logHeading')}</h2>
        <button type="button" className="history-export" onClick={() => void exportLog()}>
          {t('history.export')}
        </button>
      </header>
      {exportMessage !== null && <p role="status">{exportMessage}</p>}
      {failed && <StateMessage kind="error" title={t('history.error')} />}
      {!failed && page === null && <StateMessage kind="loading" title={t('history.loading')} />}
      {page !== null && page.total === 0 && (
        <StateMessage title={t('history.empty.title')} text={t('history.empty.text')} />
      )}
      {page !== null && entries.length > 0 && (
        <>
          <table className="history-table">
            <thead>
              <tr>
                <th scope="col">{t('history.col.when')}</th>
                <th scope="col">{t('history.col.what')}</th>
                <th scope="col">{t('history.col.where')}</th>
                <th scope="col" className="history-r">
                  {t('history.col.size')}
                </th>
                <th scope="col">{t('history.col.state')}</th>
                <th scope="col">
                  <span className="visually-hidden">{t('history.col.details')}</span>
                </th>
              </tr>
            </thead>
            {days.map((day) => (
              <tbody key={day.key}>
                <tr className="history-day">
                  <th scope="rowgroup" colSpan={6}>
                    <span>{day.time === null ? t('history.dayUnknown') : date(day.time)}</span>
                    {day.freedBytes > 0 && (
                      <span className="history-day-total">
                        {t('history.dayFreed', { size: bytes(day.freedBytes) })}
                      </span>
                    )}
                  </th>
                </tr>
                {day.entries.map((entry) => {
                  const isOpen = open.has(entry.key);
                  const detailId = `history-detail-${entry.key}`;
                  const count = entry.items.length;
                  return (
                    <Fragment key={entry.key}>
                      <tr className="history-row" data-open={isOpen}>
                        <td className="num">{entry.time === null ? '' : dateTime(entry.time)}</td>
                        <td>
                          <span className="history-what">{title(entry)}</span>
                          <span className="history-sub">
                            {entry.drive !== null && (
                              <span className="num">{`${entry.drive}:`}</span>
                            )}
                            {entry.drive !== null && count > 0 && ' / '}
                            {entry.destination !== 'note' &&
                              t(count === 1 ? 'history.itemsOne' : 'history.itemsMany', {
                                count,
                              })}
                            {entry.dryRun && ` / ${t('history.dryRun')}`}
                          </span>
                        </td>
                        <td>{t(DEST_LABEL[entry.destination])}</td>
                        <td className="num history-r">
                          {entry.movedBytes > 0 ? bytes(entry.movedBytes) : ''}
                        </td>
                        <td>
                          <span className="history-state" data-kind={entry.kind}>
                            {entry.kind === 'partial'
                              ? t('history.partial')
                              : t(RESULT_LABEL[entry.kind])}
                          </span>
                        </td>
                        <td className="history-r">
                          <button
                            type="button"
                            className="btn-ghost"
                            aria-expanded={isOpen}
                            aria-controls={detailId}
                            onClick={() => toggle(entry.key)}
                          >
                            {isOpen ? t('history.hide') : t('history.show')}
                            <span className="visually-hidden">{` ${title(entry)}`}</span>
                          </button>
                        </td>
                      </tr>
                      {isOpen && (
                        <tr className="history-detail" id={detailId}>
                          <td colSpan={6}>
                            <ul className="history-items">
                              {entry.items.map((item, index) => (
                                <li key={index}>
                                  <span className="history-path">
                                    {item.path !== null && <UntrustedText value={item.path} />}
                                  </span>
                                  <span className="num">
                                    {item.size > 0 ? bytes(item.size) : ''}
                                  </span>
                                  <span>
                                    {t(RESULT_LABEL[item.kind])}
                                    {item.reason !== null && ` (${t(item.reason)})`}
                                  </span>
                                  {item.untrustedAfter !== null && (
                                    <span role="alert" className="history-warn">
                                      {t('cleanup.results.untrustedAfter', { reason: '' })}
                                      <UntrustedText value={item.untrustedAfter} />
                                    </span>
                                  )}
                                </li>
                              ))}
                            </ul>
                            {entry.destination === 'recycle' && (
                              <p className="history-note">{t('history.restoreHint')}</p>
                            )}
                          </td>
                        </tr>
                      )}
                    </Fragment>
                  );
                })}
              </tbody>
            ))}
          </table>
          <footer className="history-pager">
            <p className="num">
              {t('history.range', {
                from: page.offset + 1,
                to: page.offset + page.items.length,
                total: page.total,
              })}
            </p>
            <div className="history-pager-actions">
              <button
                type="button"
                disabled={offset === 0}
                onClick={() => setOffset(Math.max(0, offset - PAGE))}
              >
                {t('history.previous')}
              </button>
              <button
                type="button"
                disabled={offset + PAGE >= page.total}
                onClick={() => setOffset(offset + PAGE)}
              >
                {t('history.next')}
              </button>
            </div>
          </footer>
        </>
      )}
    </section>
  );
}
