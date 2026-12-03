import { useState } from 'react';

import { useI18n } from '../../i18n';
import { IpcError } from '../../ipc/types';
import type { CleanReportDto, IpcApi } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import {
  RESULT_LABEL,
  resultKind,
  untrustedAfterOfItem,
} from './cleanup-model';
import { Modal } from './Modal';

interface ResultsPanelProps {
  api: IpcApi;
  report: CleanReportDto;
  onBack: () => void;
}

/** REQ-029: «movido a la Papelera» no es «liberado»; vaciar la Papelera es un paso aparte. */
export function ResultsPanel({ api, report, onBack }: ResultsPanelProps) {
  const { t, bytes, number } = useI18n();
  const [confirmBin, setConfirmBin] = useState(false);
  const [binMessage, setBinMessage] = useState<string | null>(null);
  const [working, setWorking] = useState(false);

  const emptyBin = async () => {
    setWorking(true);
    try {
      const done = await api.emptyRecycleBin();
      setBinMessage(t('cleanup.bin.done', { items: done.items, size: bytes(done.bytes) }));
    } catch (error) {
      if (error instanceof IpcError && error.code === 'Cancelled') {
        setBinMessage(t('cleanup.bin.cancelled'));
      } else if (error instanceof IpcError && error.code === 'Busy') {
        setBinMessage(t('cleanup.results.busy'));
      } else {
        setBinMessage(
          t('cleanup.results.failedBin', {
            message: error instanceof Error ? error.message : String(error),
          }),
        );
      }
    } finally {
      setWorking(false);
      setConfirmBin(false);
    }
  };

  return (
    <section aria-labelledby="results-title">
      <h2 id="results-title">{t('cleanup.results.title')}</h2>
      {report.dry_run && <p role="status">{t('cleanup.results.dryBanner')}</p>}
      {report.cancelled && <p role="alert">{t('cleanup.results.cancelled')}</p>}
      {report.lock_was_abandoned && <p>{t('cleanup.results.abandoned')}</p>}
      {report.log_errors > 0 && (
        <p role="alert">{t('cleanup.results.logErrors', { count: report.log_errors })}</p>
      )}
      {!report.dry_run && (
        <ul className="plain-list">
          <li>
            {t('cleanup.results.movedToBin', { size: bytes(report.moved_to_recycle_bin_bytes) })}
          </li>
          <li>{t('cleanup.results.freed', { size: bytes(report.freed_bytes) })}</li>
        </ul>
      )}
      {!report.dry_run && report.moved_to_recycle_bin_bytes > 0 && (
        <p>{t('cleanup.results.binHint')}</p>
      )}
      <ul className="plain-list result-list">
        {report.items.map((item) => {
          const kind = resultKind(item.result);
          const after = untrustedAfterOfItem(item);
          return (
            <li key={item.id}>
              <UntrustedText value={item.path} /> <span>{bytes(item.size_on_disk)}</span>{' '}
              <span data-result={item.result}>{t(RESULT_LABEL[kind])}</span>
              {item.contents_recycled !== undefined && (
                <p>
                  {t('cleanup.results.contentsCounts', {
                    recycled: number(item.contents_recycled),
                    kept: number(item.contents_kept ?? 0),
                    failed: number(item.contents_failed ?? 0),
                  })}
                </p>
              )}
              {item.command_line !== undefined && (
                <p>
                  <UntrustedText value={item.command_line} />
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
      {binMessage !== null && <p role="status">{binMessage}</p>}
      <div className="modal-actions">
        <button type="button" onClick={onBack}>
          {t('cleanup.results.back')}
        </button>
        {!report.dry_run && (
          <button type="button" onClick={() => setConfirmBin(true)} disabled={working}>
            {t('cleanup.bin.empty')}
          </button>
        )}
      </div>
      {confirmBin && (
        <Modal
          title={t('cleanup.bin.title')}
          labelId="bin-title"
          onClose={() => setConfirmBin(false)}
        >
          <p>{t('cleanup.bin.text')}</p>
          <div className="modal-actions">
            <button type="button" onClick={() => setConfirmBin(false)} disabled={working}>
              {t('cleanup.preview.cancel')}
            </button>
            <button
              type="button"
              className="danger"
              onClick={() => void emptyBin()}
              disabled={working}
            >
              {t('cleanup.bin.confirm')}
            </button>
          </div>
        </Modal>
      )}
    </section>
  );
}
