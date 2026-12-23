import type { ReactNode } from 'react';

import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import type { CleanItemDto, DriveDto, ElevatedRuleResultDto, GainDto } from '../../ipc/types';
import { driveDisplayName } from '../../lib/drive-label';
import { formatDuration } from '../../lib/duration';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { reasonOf } from '../history/history-model';
import { ruleName } from '../rule-name';
import { reasonText, resultKind, untrustedAfterOfItem } from './cleanup-model';
import { Icon, useAmount } from './parts';
import { BinMessage, EmptyBinButton } from './RecycleBin';
import {
  freedBeforeStop,
  isFailed,
  isInRecycleBin,
  keptOnPurpose,
  resultOf,
  wentInPart,
  type ResultRow,
} from './results-model';
import { driveOfRun, type AdminRun, type CleanupRun, type PlanRun } from './session';

/** El disco de la limpieza como está ahora; si ya no está, como estaba. */
function useDriveNow(run: CleanupRun): DriveDto {
  const { state } = useApp();
  const was = driveOfRun(run);
  const drives = state.drives.status === 'ready' ? state.drives.drives : [];
  return drives.find((d) => d.letter === was.letter) ?? was;
}

/**
 * Se puede reintentar: el análisis sigue vivo, aunque se esté mirando otro disco, y la lista es la
 * misma. Con otra lista los ids del plan ya son de otras carpetas.
 */
function useStillValid(scanId: number, revision: number, drive: DriveDto): boolean {
  const { state } = useApp();
  return (
    state.results[drive.letter]?.scanId === scanId && revision === state.recommendationsRevision
  );
}

function useGainText(): (gain: GainDto, drive: DriveDto, withBin: boolean) => string | null {
  const { t, bytes } = useI18n();
  return (gain, drive, withBin) => {
    const size = bytes(gain.bytes);
    switch (gain.kind) {
      case 'none':
        return null;
      case 'measured':
        return withBin
          ? t('cleanup.done.gainToo', { size })
          : t('cleanup.done.freeNow', {
              drive: untrustedLabel(driveDisplayName(drive)),
              size: bytes(drive.free_bytes),
            });
      case 'estimated':
        return gain.incomplete
          ? t('cleanup.done.estimatedPart', { size })
          : t('cleanup.done.estimated', { size });
      case 'unknown':
        return t('cleanup.done.unmeasured');
    }
  };
}

function PlanResult({ run }: { run: PlanRun }) {
  const { state, cleanup, selectDrive, setView } = useApp();
  const { t, lang, bytes, number } = useI18n();
  const gainText = useGainText();
  const amount = useAmount();
  const drive = useDriveNow(run);
  const valid = useStillValid(run.plan.scanId, run.plan.revision, drive);
  const report = run.report!;
  const result = resultOf(run);
  const { rows, done, failed, waiting } = result;
  // También si lo que se paró era lo último: no queda nada sin empezar, pero se paró (0.4.2).
  const stopped =
    report.cancelled &&
    (rows.some((row) => row.left > 0) ||
      report.items.some((item) => item.result === 'command_not_run:cancelled'));
  const nameOf = (row: ResultRow) =>
    row.head === undefined ? row.ruleId : ruleName(row.head, lang, t);
  const emptied = state.binOutcome?.letter === drive.letter ? state.binOutcome.emptied : undefined;
  // Una carpeta en uso se limpia a medias: algo está en la Papelera aunque no se sepa cuánto.
  const some = result.bin > 0 || rows.some((row) => row.items.some(wentInPart));
  const inBin = some && emptied === undefined;
  const changed = some || report.gain.kind !== 'none';

  let title: string;
  const text: (string | null)[] = [];
  if (emptied !== undefined) {
    title =
      emptied.gain.kind === 'measured' && emptied.gain.bytes > 0
        ? t('cleanup.done.more', { size: bytes(emptied.gain.bytes) })
        : t('cleanup.bin.done');
    text.push(
      t('cleanup.done.binEmpty', {
        drive: untrustedLabel(driveDisplayName(drive)),
        size: bytes(drive.free_bytes),
      }),
    );
  } else {
    if (stopped) title = t('cleanup.done.stopped');
    else if (failed.length > 0)
      title =
        done.length > 0
          ? t('cleanup.done.some', { count: number(done.length), total: number(rows.length) })
          : t(changed ? 'cleanup.done.partly' : 'cleanup.done.none');
    else if (inBin) title = t('cleanup.done.inBin', { size: bytes(result.bin) });
    else if (report.gain.kind === 'measured' && report.gain.bytes > 0)
      title = t('cleanup.done.more', { size: bytes(report.gain.bytes) });
    else title = t('cleanup.done.finished');
    if (inBin)
      text.push(
        stopped || failed.length > 0
          ? result.bin > 0
            ? t('cleanup.done.binStill', { size: bytes(result.bin) })
            : t('cleanup.done.binPart')
          : t('cleanup.done.binHint'),
      );
    text.push(
      changed
        ? gainText(report.gain, drive, inBin || stopped || failed.length > 0)
        : t('cleanup.done.nothing'),
    );
  }
  // 0.4.1: lo que no cupo en la Papelera ya no está en ella: Windows lo borró para siempre.
  const overflowed = rows
    .flatMap((row) => row.items)
    .filter((item) => item.bin_overflowed)
    .reduce((sum, item) => sum + (item.disk_freed ?? item.size_on_disk), 0);
  if (overflowed > 0) text.push(t('cleanup.done.overflowed', { size: bytes(overflowed) }));

  const canRetry = result.retry.length > 0 && valid;
  const retry = () => {
    if (state.drive !== drive.letter) {
      selectDrive(drive.letter);
      setView('cleanup');
    }
    cleanup.retry({ ...run.plan, drive, ids: result.retry }, state.recommendationsRevision);
  };

  const whyOf = (item: CleanItemDto): string => {
    const freed = freedBeforeStop(item);
    if (freed !== null) return t('cleanup.done.stoppedFreed', { size: bytes(freed) });
    if (item.reasons !== undefined && item.reasons.length > 0)
      return item.reasons.map((r) => reasonText(t, r)).join('; ');
    const key = reasonOf(item.result, item.detail ?? null);
    if (key !== null) return t(key);
    const left = item.contents_failed ?? 0;
    if (left > 0) return t('cleanup.done.stay', { count: left });
    return t(
      resultKind(item.result) === 'notRecycled'
        ? 'cleanup.result.notRecycled'
        : 'cleanup.results.skippedNoReason',
    );
  };
  const advice = (item: CleanItemDto): string | null => {
    const key = reasonOf(item.result, item.detail ?? null);
    const left = item.contents_failed ?? 0;
    if (key === 'history.reason.inUse' || left > 0) return t('cleanup.done.adviceInUse');
    if (key === 'history.reason.accessDenied') return t('cleanup.done.adviceDenied');
    if (key === 'history.reason.changed') return t('cleanup.done.adviceChanged');
    return null;
  };

  const stateOf = (row: ResultRow): string => {
    const items = row.items;
    if (items.every((i) => i.action === 'command')) {
      const tool = run.plan.preview?.items.find((i) => i.id === items[0]!.id)?.command?.tool;
      return t('cleanup.done.byTool', { tool: untrustedLabel(tool ?? '') });
    }
    if (items.some((i) => i.bin_overflowed)) return t('cleanup.done.rowOverflowed');
    if (items.some((i) => isInRecycleBin(i.result)))
      return t(emptied === undefined ? 'cleanup.done.rowBin' : 'cleanup.done.rowBinEmpty');
    if (items.some((i) => i.action === 'permanent_delete')) return t('cleanup.done.rowForever');
    return t('cleanup.done.rowClean');
  };

  const keptText = (row: ResultRow): string => {
    const count = keptOnPurpose(row.items);
    return count > 0 ? ` ${t('cleanup.done.kept', { count })}` : '';
  };

  const line = (row: ResultRow, children: ReactNode) => (
    <li key={row.ruleId} className="confirm-row" data-rule={row.ruleId} data-state={row.state}>
      <h2>
        <UntrustedText value={nameOf(row)} />
      </h2>
      <span className="num confirm-size">{amount(row.bytes, row.upTo)}</span>
      {children}
      {row.left > 0 && (
        <p className="confirm-what">
          {t('cleanup.done.leftRow', {
            count: number(row.items.length - row.left),
            total: number(row.items.length),
          })}
        </p>
      )}
      {row.items.map((item) => {
        const after = untrustedAfterOfItem(item);
        return (
          after !== null && (
            <p key={item.id} role="alert" className="clean-note confirm-warn" data-tone="warn">
              <Icon name="warn" />
              {t('cleanup.results.untrustedAfter', { reason: untrustedLabel(after) })}
            </p>
          )
        );
      })}
    </li>
  );

  return (
    <div className="clean clean-wide">
      <p className="clean-meta" data-other-drive={drive.letter !== state.drive || undefined}>
        {t('cleanup.done.driveOf', { drive: untrustedLabel(driveDisplayName(drive)) })}
        {run.took !== null && ` · ${t('cleanup.done.took', { time: formatDuration(run.took) })}`}
      </p>
      <h1 tabIndex={-1}>{title}</h1>
      <p role="status">{text.filter((s) => s !== null).join(' ')}</p>
      {failed.length > 0 && (
        <ul className="confirm-rows" aria-label={t('cleanup.done.failedList')}>
          {failed.map((row) => {
            const bad = row.items.filter(isFailed);
            const tips = [...new Set(bad.map(advice).filter((s) => s !== null))];
            return line(
              row,
              <>
                <p className="clean-note confirm-warn" data-tone="warn">
                  <Icon name="warn" />
                  <span>
                    {t(
                      bad.length + row.left < row.items.length ||
                        bad.some((i) => wentInPart(i) || freedBeforeStop(i) !== null)
                        ? 'cleanup.done.partlyRow'
                        : 'cleanup.done.failedRow',
                    )}
                    {': '}
                    <UntrustedText value={[...new Set(bad.map(whyOf))].join('; ')} />
                    {'.'}
                    {tips.length > 0 && ` ${tips.join(' ')}`}
                  </span>
                </p>
                {bad.length > 0 && row.items.length > 1 && (
                  <ul className="clean-paths confirm-what">
                    {bad.map((item) => (
                      <li key={item.id}>
                        <UntrustedText value={item.path} selectable />
                        <span className="num">{bytes(item.size_on_disk)}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </>,
            );
          })}
        </ul>
      )}
      <div className="clean-acts">
        {canRetry && (
          <button
            type="button"
            className="btn-primary"
            aria-busy={state.preparing || undefined}
            onClick={() => {
              if (!state.preparing) retry();
            }}
          >
            {t('cleanup.done.retry')}
          </button>
        )}
        {inBin && <EmptyBinButton drive={drive} primary={!canRetry} />}
        <button
          type="button"
          className={canRetry || inBin ? 'clean-go' : 'btn-primary'}
          onClick={cleanup.dismiss}
        >
          {t(inBin && !stopped && !canRetry ? 'cleanup.done.leave' : 'cleanup.done.back')}
        </button>
      </div>
      {emptied === undefined && <BinMessage drive={drive} />}
      {result.retry.length > 0 && !valid && <p className="clean-note">{t('cleanup.done.stale')}</p>}
      {state.notice !== null && state.notice.kind !== 'changed' && (
        <p role="alert" className="clean-note" data-tone="warn">
          {state.notice.kind === 'failed'
            ? t('cleanup.notice.failed', { error: untrustedLabel(state.notice.message) })
            : t(state.notice.kind === 'busy' ? 'cleanup.notice.busy' : 'cleanup.notice.cancelled')}
        </p>
      )}
      {done.length > 0 && (
        <ul className="confirm-rows" aria-label={t('cleanup.done.doneList')}>
          {done.map((row) =>
            line(
              row,
              <p className="confirm-what">
                {stateOf(row)}
                {keptText(row)}
              </p>,
            ),
          )}
        </ul>
      )}
      {waiting.length > 0 && (
        <p className="clean-note">
          {t('cleanup.done.waiting', { names: untrustedLabel(waiting.map(nameOf).join(', ')) })}
        </p>
      )}
      {inBin && <p className="clean-note">{t('history.restoreHint')}</p>}
      {report.lock_was_abandoned && <p className="clean-note">{t('cleanup.results.abandoned')}</p>}
      {report.log_errors > 0 && (
        <p role="alert" className="clean-note" data-tone="warn">
          {t('cleanup.results.logErrors', { count: report.log_errors })}
        </p>
      )}
    </div>
  );
}

function AdminResult({ run }: { run: AdminRun }) {
  const { state, cleanup } = useApp();
  const { t, lang, bytes, number } = useI18n();
  const gainText = useGainText();
  const drive = useDriveNow(run);
  const valid = useStillValid(run.scanId, run.revision, drive);
  const report = run.report!;
  const of = (...kinds: ElevatedRuleResultDto['result'][]) =>
    report.items.filter((i) => kinds.includes(i.result));
  const failed = of('failed', 'in_use', 'partial');
  const waiting = of('cancelled');
  const done = of('done', 'nothing');
  const { gain } = report;
  const changed = gain.kind !== 'none';
  const nameOf = (ruleId: string) => {
    const head = run.candidates.find((c) => c.rule_id === ruleId);
    return head === undefined ? ruleId : ruleName(head, lang, t);
  };

  let title: string;
  if (waiting.length > 0) title = t('cleanup.done.stopped');
  else if (failed.length > 0)
    title =
      done.length > 0
        ? t('cleanup.done.some', {
            count: number(done.length),
            total: number(report.items.length),
          })
        : t(changed ? 'cleanup.done.partly' : 'cleanup.done.none');
  else if (gain.kind === 'measured' && gain.bytes > 0)
    title = t('cleanup.done.more', { size: bytes(gain.bytes) });
  else title = t(changed ? 'cleanup.done.finished' : 'cleanup.done.none');

  const again = new Set(failed.map((i) => i.rule_id));
  const canRetry = again.size > 0 && valid;
  const line = (item: ElevatedRuleResultDto) => {
    const fine = item.result === 'done' || item.result === 'nothing';
    return (
      <li key={item.rule_id} className="confirm-row" data-result={item.result}>
        <h2>
          <UntrustedText value={nameOf(item.rule_id)} />
        </h2>
        <span className="num confirm-size">{bytes(item.freed_bytes)}</span>
        <p
          className={fine ? 'confirm-what' : 'clean-note confirm-warn'}
          data-tone={fine ? undefined : 'warn'}
        >
          {!fine && <Icon name="warn" />}
          <span>
            {t(`cleanup.elevated.result.${item.result}`, { size: bytes(item.freed_bytes) })}{' '}
            {t('cleanup.elevated.detail', {
              deleted: item.deleted,
              kept: item.kept,
              failed: item.failed,
            })}
          </span>
        </p>
      </li>
    );
  };

  return (
    <div className="clean clean-wide">
      <p className="clean-meta" data-other-drive={drive.letter !== state.drive || undefined}>
        {t('cleanup.done.driveOf', { drive: untrustedLabel(driveDisplayName(drive)) })}
        {run.took !== null && ` · ${t('cleanup.done.took', { time: formatDuration(run.took) })}`}
      </p>
      <h1 tabIndex={-1}>{title}</h1>
      <p role="status">
        {changed
          ? gainText(gain, drive, waiting.length + failed.length > 0)
          : t('cleanup.done.nothing')}
      </p>
      {failed.length > 0 && (
        <ul className="confirm-rows" aria-label={t('cleanup.done.failedList')}>
          {failed.map(line)}
        </ul>
      )}
      <div className="clean-acts">
        {canRetry && (
          <button
            type="button"
            className="btn-primary"
            onClick={() =>
              cleanup.startAdmin({
                scanId: run.scanId,
                drive,
                candidates: run.candidates.filter((c) => again.has(c.rule_id)),
                revision: state.recommendationsRevision,
              })
            }
          >
            {t('cleanup.done.retry')}
          </button>
        )}
        <button
          type="button"
          className={canRetry ? 'clean-go' : 'btn-primary'}
          onClick={cleanup.dismiss}
        >
          {t('cleanup.done.back')}
        </button>
      </div>
      {again.size > 0 && !valid && <p className="clean-note">{t('cleanup.done.stale')}</p>}
      {done.length > 0 && (
        <ul className="confirm-rows" aria-label={t('cleanup.done.doneList')}>
          {done.map(line)}
        </ul>
      )}
      {waiting.length > 0 && (
        <p className="clean-note">
          {t('cleanup.done.waiting', {
            names: untrustedLabel(waiting.map((i) => nameOf(i.rule_id)).join(', ')),
          })}
        </p>
      )}
    </div>
  );
}

/**
 * Resultado (REQ-010, REQ-011): primero lo que falló, con su motivo y qué hacer; lo ganado, medido,
 * y aparte de lo que sigue en la Papelera.
 */
export function ResultsPanel({ run }: { run: CleanupRun }) {
  return run.kind === 'plan' ? <PlanResult run={run} /> : <AdminResult run={run} />;
}
