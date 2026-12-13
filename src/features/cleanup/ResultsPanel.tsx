import { useState } from 'react';

import { useI18n } from '../../i18n';
import { IpcError } from '../../ipc/types';
import type { CleanReportDto, IpcApi } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { RESULT_LABEL, reasonText, resultKind, untrustedAfterOfItem } from './cleanup-model';
import { ModalDialog } from '../../components/ModalDialog';
import './review.css';
import { reasonOf } from '../history/history-model';

interface ResultsPanelProps {
  api: IpcApi;
  report: CleanReportDto;
  onBack: () => void;
  /** Vuelve al Resumen; sin esta prop solo se ofrece volver a la lista de Limpieza. */
  onSummary?: () => void;
  /** Vaciar la Papelera libera espacio: el disco se vuelve a leer. */
  onSpaceChanged?: () => void;
}

/** REQ-029: «movido a la Papelera» no es «liberado»; vaciar la Papelera es un paso aparte. */
export function ResultsPanel({
  api,
  report,
  onBack,
  onSummary,
  onSpaceChanged,
}: ResultsPanelProps) {
  const { t, bytes, number } = useI18n();
  const [confirmBin, setConfirmBin] = useState(false);
  const [binMessage, setBinMessage] = useState<string | null>(null);
  const [working, setWorking] = useState(false);

  const emptyBin = async () => {
    setWorking(true);
    try {
      const done = await api.emptyRecycleBin();
      setBinMessage(t('cleanup.bin.done', { items: done.items, size: bytes(done.bytes) }));
      onSpaceChanged?.();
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

  const okKinds = new Set(['freed', 'partiallyFreed']);
  const forever = report.items
    .filter((item) => item.action === 'permanent_delete' && okKinds.has(resultKind(item.result)))
    .reduce((sum, item) => sum + item.size_on_disk, 0);
  const byTool = Math.max(0, report.freed_bytes - forever);
  const destinations = [
    {
      key: 'recycle',
      label: t('cleanup.review.legendRecycle'),
      size: report.moved_to_recycle_bin_bytes,
    },
    { key: 'tool', label: t('cleanup.review.legendTool'), size: byTool },
    { key: 'permanent', label: t('cleanup.review.legendPermanent'), size: forever },
  ];
  const skipped = report.items.filter((item) => resultKind(item.result) === 'skipped');
  // Lo que no se llegó a hacer va primero: es lo que el usuario tiene que saber.
  const notRun = report.items.filter((item) => resultKind(item.result) === 'notRun');
  const others = report.items.filter(
    (item) => !['skipped', 'notRun'].includes(resultKind(item.result)),
  );

  const row = (item: (typeof report.items)[number], key: number) => {
    const kind = resultKind(item.result);
    const after = untrustedAfterOfItem(item);
    const reason = reasonOf(item.result, null);
    const why =
      item.reasons !== undefined && item.reasons.length > 0
        ? item.reasons.map((r) => reasonText(t, r)).join('; ')
        : null;
    const left = kind === 'partiallyFreed' ? (item.contents_failed ?? 0) : 0;
    return (
      <li key={key} className="result-row" data-kind={kind}>
        <span className="result-path">
          <UntrustedText value={item.path} />
        </span>
        <span className="result-size num">{bytes(item.size_on_disk)}</span>
        <span className="result-state mark-cell" data-result={item.result}>
          <i className="mk" aria-hidden="true" />
          {t(RESULT_LABEL[kind])}
          {kind === 'skipped' && ` (${t(reason ?? 'cleanup.results.skippedNoReason')})`}
          {(kind === 'failed' || (kind === 'notRun' && why === null)) &&
            reason !== null &&
            ` (${t(reason)})`}
        </span>
        {item.contents_recycled !== undefined && (
          <p className="result-extra">
            {t('cleanup.results.contentsCounts', {
              recycled: number(item.contents_recycled),
              kept: number(item.contents_kept ?? 0),
              failed: number(item.contents_failed ?? 0),
            })}
          </p>
        )}
        {why !== null && (
          <p className="result-extra">
            {t('cleanup.preview.reason')}
            {':'} <UntrustedText value={why} />
          </p>
        )}
        {left > 0 && (
          <p className="result-extra">
            {left === 1
              ? t('cleanup.results.leftOne')
              : t('cleanup.results.left', { count: number(left) })}
          </p>
        )}
        {item.command_line !== undefined && (
          <p className="result-extra">
            <UntrustedText value={item.command_line} />
          </p>
        )}
        {after !== null && (
          <p role="alert" className="result-extra">
            {t('cleanup.results.untrustedAfter', { reason: '' })}
            <UntrustedText value={after} />
          </p>
        )}
      </li>
    );
  };

  return (
    <section className="results" aria-labelledby="results-title">
      <h2 id="results-title">{t('cleanup.results.title')}</h2>
      {report.dry_run && <p role="status">{t('cleanup.results.dryBanner')}</p>}
      {report.cancelled && <p role="alert">{t('cleanup.results.cancelled')}</p>}
      {report.lock_was_abandoned && <p>{t('cleanup.results.abandoned')}</p>}
      {report.log_errors > 0 && (
        <p role="alert">{t('cleanup.results.logErrors', { count: report.log_errors })}</p>
      )}
      {!report.dry_run && (
        <div className="results-summary">
          <div className="results-total">
            <p className="results-total-label">{t('cleanup.results.freedTotal')}</p>
            <p className="results-total-size num">{bytes(report.freed_bytes)}</p>
            <p className="results-total-note">{t('cleanup.results.freedTotalNote')}</p>
          </div>
          <dl className="results-dest" aria-label={t('cleanup.results.byDestination')}>
            {destinations.map((d) => (
              <div key={d.key} className="results-dest-row">
                <dt>
                  <i className="review-key" data-dest={d.key} aria-hidden="true" />
                  {d.label}
                </dt>
                <dd className="num">{bytes(d.size)}</dd>
              </div>
            ))}
          </dl>
        </div>
      )}
      {!report.dry_run && report.moved_to_recycle_bin_bytes > 0 && (
        <p className="results-hint">
          {t('cleanup.results.binHint')} {t('history.restoreHint')}
        </p>
      )}
      {notRun.length > 0 && (
        <>
          <h3 className="results-sub">
            {t('cleanup.results.notRunHeading', {
              count: number(notRun.length),
              size: bytes(notRun.reduce((sum, item) => sum + item.size_on_disk, 0)),
            })}
          </h3>
          <ul className="result-rows">{notRun.map((item) => row(item, item.id))}</ul>
        </>
      )}
      {others.length > 0 && (
        <ul className="result-rows">{others.map((item) => row(item, item.id))}</ul>
      )}
      {skipped.length > 0 && (
        <>
          <h3 className="results-sub">
            {t('cleanup.results.skippedHeading', { count: number(skipped.length) })}
          </h3>
          <ul className="result-rows">{skipped.map((item) => row(item, item.id))}</ul>
        </>
      )}
      {binMessage !== null && <p role="status">{binMessage}</p>}
      <div className="results-actions">
        {onSummary !== undefined && (
          <button type="button" className="btn-primary" onClick={onSummary}>
            {t('cleanup.results.backSummary')}
          </button>
        )}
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
        <ModalDialog
          title={t('cleanup.bin.title')}
          onDismiss={working ? undefined : () => setConfirmBin(false)}
          actions={
            <>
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
            </>
          }
        >
          <p>{t('cleanup.bin.text')}</p>
        </ModalDialog>
      )}
    </section>
  );
}
