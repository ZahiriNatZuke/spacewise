import { useEffect, useState } from 'react';

import { useI18n } from '../../i18n';
import { IpcError } from '../../ipc/types';
import type { CandidateDto, CleanReportDto, IpcApi, PreviewDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { isBlocked, needsApproval, permanentOffered } from './cleanup-model';
import { ruleLoses } from '../rule-name';
import { Modal } from './Modal';

interface PreviewDialogProps {
  api: IpcApi;
  preview: PreviewDto;
  candidates: ReadonlyMap<number, CandidateDto>;
  onClose: () => void;
  onDone: (report: CleanReportDto) => void;
}

/**
 * Vista previa, confirmación y doble confirmación del borrado definitivo (REQ-050). Aquí no se
 * borra nada por sí solo: `run_cleanup` solo se llama desde el botón de confirmar, y la segunda
 * confirmación del borrado definitivo la hace el diálogo nativo del backend.
 */
export function PreviewDialog({ api, preview, candidates, onClose, onDone }: PreviewDialogProps) {
  const { t, lang, bytes } = useI18n();
  const [permanent, setPermanent] = useState<ReadonlySet<number>>(new Set());
  const [approved, setApproved] = useState<ReadonlySet<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [working, setWorking] = useState(false);
  const [step, setStep] = useState<'main' | 'permanent'>('main');
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    api.getCleanupBusy().then(
      (value) => {
        if (alive) setBusy(value);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api]);

  const runnable = preview.items.filter((item) => !isBlocked(item.command));
  const pending = runnable.filter((item) => needsApproval(item.command) && !approved.has(item.id));
  const permanentItems = runnable.filter((item) => permanent.has(item.id));
  const canConfirm = !busy && !working && runnable.length > 0 && pending.length === 0;

  const fail = (error: unknown) => {
    if (error instanceof IpcError && error.code === 'Cancelled') {
      setMessage(t('cleanup.results.cancelledNothing'));
    } else if (error instanceof IpcError && error.code === 'Busy') {
      setBusy(true);
      setMessage(t('cleanup.results.busy'));
    } else {
      setMessage(error instanceof Error ? error.message : String(error));
    }
    setStep('main');
  };

  const run = async (action: () => Promise<CleanReportDto>) => {
    setWorking(true);
    setMessage(null);
    try {
      onDone(await action());
    } catch (error) {
      fail(error);
    } finally {
      setWorking(false);
    }
  };

  const approve = async (id: number) => {
    setMessage(null);
    try {
      await api.confirmUnknownTool(preview.plan_id, id);
      setApproved((prev) => new Set(prev).add(id));
    } catch (error) {
      if (error instanceof IpcError && error.code === 'Cancelled') {
        setMessage(t('cleanup.preview.approveCancelled'));
      } else {
        fail(error);
      }
    }
  };

  const doRun = () =>
    run(() =>
      api.runCleanup(
        preview.plan_id,
        runnable.map((item) => item.id),
        permanentItems.map((item) => item.id),
      ),
    );

  const toggle = (id: number) =>
    setPermanent((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  if (step === 'permanent') {
    const total = permanentItems.reduce((sum, item) => sum + item.size_on_disk, 0);
    return (
      <Modal
        title={t('cleanup.permanent.title')}
        labelId="permanent-title"
        onClose={() => setStep('main')}
      >
        <p>{t('cleanup.permanent.intro')}</p>
        <ul className="plain-list">
          {permanentItems.map((item) => (
            <li key={item.id}>
              <UntrustedText value={item.path} /> <span>{bytes(item.size_on_disk)}</span>
            </li>
          ))}
        </ul>
        <p>
          <strong>{t('cleanup.permanent.total', { size: bytes(total) })}</strong>
        </p>
        <p>{t('cleanup.permanent.next')}</p>
        {message !== null && <p role="alert">{message}</p>}
        <div className="modal-actions">
          <button type="button" onClick={() => setStep('main')} disabled={working}>
            {t('cleanup.permanent.back')}
          </button>
          <button type="button" className="danger" onClick={() => void doRun()} disabled={working}>
            {working ? t('cleanup.preview.working') : t('cleanup.permanent.continue')}
          </button>
        </div>
      </Modal>
    );
  }

  return (
    <Modal title={t('cleanup.preview.title')} labelId="preview-title" onClose={onClose}>
      <p>{t('cleanup.preview.intro')}</p>
      <ul className="plain-list preview-list">
        {preview.items.map((item) => {
          const command = item.command;
          const candidate = candidates.get(item.candidate_id);
          const loses = candidate === undefined ? null : ruleLoses(candidate, lang, t);
          return (
            <li key={item.id} className="preview-item">
              <div>
                <UntrustedText value={item.path} /> <span>{bytes(item.size_on_disk)}</span>{' '}
                <span>
                  {t(
                    item.action === 'command' ? 'cleanup.method.command' : 'cleanup.method.recycle',
                  )}
                </span>
              </div>
              <p className="preview-loses">
                {t('cleanup.loses')}
                {':'} {loses === null ? t('summary.losesUnknown') : <UntrustedText value={loses} />}
              </p>
              {command !== undefined && (
                <div className="preview-command">
                  <p>
                    {t('cleanup.preview.command')}
                    {':'} <UntrustedText value={command.command_line} />
                  </p>
                  <p role={isBlocked(command) ? 'alert' : undefined}>
                    {t(`cleanup.preview.verification.${command.verification}`)}
                  </p>
                  {command.reason !== undefined && (
                    <p>
                      {t('cleanup.preview.reason')}
                      {':'} <UntrustedText value={command.reason} />
                    </p>
                  )}
                  {command.sha256 !== undefined && (
                    <p>
                      {t('cleanup.preview.sha')}
                      {':'} <UntrustedText value={command.sha256} />
                    </p>
                  )}
                  {needsApproval(command) &&
                    (approved.has(item.id) ? (
                      <p>{t('cleanup.preview.approved')}</p>
                    ) : (
                      <button type="button" onClick={() => void approve(item.id)}>
                        {t('cleanup.preview.approve')}
                      </button>
                    ))}
                </div>
              )}
              {permanentOffered(item, candidate) && (
                <label className="check-row">
                  <input
                    type="checkbox"
                    checked={permanent.has(item.id)}
                    onChange={() => toggle(item.id)}
                  />
                  {t('cleanup.preview.permanent')}
                </label>
              )}
            </li>
          );
        })}
      </ul>
      <p>
        <strong>{t('cleanup.preview.total', { size: bytes(preview.total_bytes) })}</strong>
      </p>
      {busy && <p role="alert">{t('cleanup.preview.busy')}</p>}
      {pending.length > 0 && <p>{t('cleanup.preview.needApproval')}</p>}
      {runnable.length === 0 && <p>{t('cleanup.preview.nothingRunnable')}</p>}
      {message !== null && <p role="alert">{message}</p>}
      <div className="modal-actions">
        <button type="button" onClick={onClose} disabled={working}>
          {t('cleanup.preview.cancel')}
        </button>
        <button
          type="button"
          disabled={working || busy || runnable.length === 0}
          onClick={() => void run(() => api.dryRun(preview.plan_id))}
        >
          {t('cleanup.preview.dryRun')}
        </button>
        <button
          type="button"
          className="primary"
          disabled={!canConfirm}
          onClick={() => (permanentItems.length > 0 ? setStep('permanent') : void doRun())}
        >
          {working
            ? t('cleanup.preview.working')
            : permanentItems.length > 0
              ? t('cleanup.preview.confirmPermanent')
              : t('cleanup.preview.confirm')}
        </button>
      </div>
    </Modal>
  );
}
