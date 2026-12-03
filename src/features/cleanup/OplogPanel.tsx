import { useEffect, useState } from 'react';

import { useI18n } from '../../i18n';
import type { IpcApi, OplogPage } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { recordText, untrustedAfterOf } from './cleanup-model';

const PAGE = 50;

interface OplogPanelProps {
  api: IpcApi;
}

/** Visor y exportación del registro; la ruta original sirve para restaurar desde la Papelera. */
export function OplogPanel({ api }: OplogPanelProps) {
  const { t, bytes } = useI18n();
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<OplogPage | null>(null);
  const [failed, setFailed] = useState(false);
  const [exportMessage, setExportMessage] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    api.getOplog(offset, PAGE).then(
      (value) => {
        if (alive) {
          setPage(value);
          setFailed(false);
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

  const exportLog = async () => {
    try {
      const done = await api.exportOplog();
      setExportMessage(
        done.exported
          ? t('cleanup.oplog.exported', { lines: done.lines })
          : t('cleanup.oplog.exportCancelled'),
      );
    } catch (error) {
      setExportMessage(error instanceof Error ? error.message : String(error));
    }
  };

  return (
    <section aria-labelledby="oplog-title">
      <h2 id="oplog-title">{t('cleanup.oplog.title')}</h2>
      {failed && <p role="alert">{t('cleanup.oplog.error')}</p>}
      {page !== null && page.items.length === 0 && <p>{t('cleanup.oplog.empty')}</p>}
      {page !== null && page.items.length > 0 && (
        <>
          <ul className="plain-list oplog-list">
            {page.items.map((record, index) => {
              const path = recordText(record, 'path');
              const detail = recordText(record, 'detail');
              const after = untrustedAfterOf(detail);
              const size = record['size'];
              return (
                <li key={`${page.offset}-${index}`}>
                  <span>{recordText(record, 'time', 'ts') ?? ''}</span>{' '}
                  <UntrustedText value={recordText(record, 'rule', 'rule_id') ?? ''} />{' '}
                  <span>{recordText(record, 'action', 'op') ?? ''}</span>{' '}
                  <span>{recordText(record, 'result') ?? ''}</span>
                  {typeof size === 'number' && size > 0 && <span> {bytes(size)}</span>}
                  {path !== null && (
                    <p>
                      {t('cleanup.oplog.restore')}
                      {':'} <UntrustedText value={path} />
                    </p>
                  )}
                  {detail !== null && (
                    <p>
                      <UntrustedText value={detail} />
                    </p>
                  )}
                  {after !== null && (
                    <p role="alert">
                      {t('cleanup.results.untrustedAfter', { reason: '' })}
                      <UntrustedText value={after} />
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
          <p>
            {t('cleanup.oplog.range', {
              from: page.offset + 1,
              to: page.offset + page.items.length,
              total: page.total,
            })}
          </p>
          <div className="modal-actions">
            <button
              type="button"
              disabled={offset === 0}
              onClick={() => setOffset(Math.max(0, offset - PAGE))}
            >
              {t('cleanup.oplog.previous')}
            </button>
            <button
              type="button"
              disabled={offset + PAGE >= page.total}
              onClick={() => setOffset(offset + PAGE)}
            >
              {t('cleanup.oplog.next')}
            </button>
          </div>
        </>
      )}
      <button type="button" onClick={() => void exportLog()}>
        {t('cleanup.oplog.export')}
      </button>
      {exportMessage !== null && <p role="status">{exportMessage}</p>}
    </section>
  );
}
