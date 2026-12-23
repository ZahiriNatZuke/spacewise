import { useI18n, type MessageKey } from '../../i18n';
import type { TaskOutcome, TaskResultDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';

const OUTCOME_LABEL: Record<TaskOutcome, MessageKey> = {
  scanned: 'schedule.result.scanned',
  cleaned: 'schedule.result.cleaned',
  skipped: 'schedule.result.skipped',
  invalid: 'schedule.result.invalid',
  failed: 'schedule.result.failed',
  started: 'schedule.result.started',
};

/** Longest a scheduled task may run before Windows cuts it (the task's `PT2H` limit). */
const TASK_LIMIT_MS = 2 * 60 * 60 * 1000;

/** A result still on `started` is running until the task's limit passes; after that it was cut. */
export function startedState(startedUtc: string, now: number): 'running' | 'interrupted' {
  return now - Date.parse(startedUtc) < TASK_LIMIT_MS ? 'running' : 'interrupted';
}

/** Una línea con el resultado: qué pasó y cuánto espacio. */
export function useResultSummary() {
  const { t, bytes, dateTime } = useI18n();
  return (result: TaskResultDto): string => {
    const started = new Date(result.started_utc);
    const when = Number.isNaN(started.getTime()) ? '' : dateTime(started);
    const detail =
      result.outcome === 'scanned'
        ? t('schedule.result.foundBytes', { size: bytes(result.found_bytes) })
        : result.outcome === 'cleaned'
          ? t('schedule.result.movedBytes', {
              size: bytes(result.moved_to_recycle_bin_bytes),
              done: result.items_done,
              total: result.items_total,
              skipped: result.items_skipped,
            })
          : '';
    const label =
      result.outcome === 'started' && startedState(result.started_utc, Date.now()) === 'interrupted'
        ? 'schedule.result.interrupted'
        : OUTCOME_LABEL[result.outcome];
    return [t(label), detail, when].filter((p) => p !== '').join(' · ');
  };
}

/** Resultado completo de la última ejecución, incluidos avisos, reglas frenadas y errores (REQ-069, REQ-071). */
export function LastResult({
  result,
  nameOf,
}: {
  result: TaskResultDto | null;
  /** Nombre de una limpieza por su id. */
  nameOf: (ruleId: string) => string;
}) {
  const { t, bytes } = useI18n();
  const summarize = useResultSummary();
  if (result === null) return <p className="sched-note">{t('schedule.result.none')}</p>;
  const problem = result.outcome === 'failed' || result.outcome === 'invalid';
  return (
    <div className="sched-result" data-outcome={result.outcome}>
      <p className={problem ? 'sched-problem' : undefined} role={problem ? 'alert' : undefined}>
        {!result.seen && <span className="sched-unseen">{t('schedule.result.unseen')}</span>}
        {summarize(result)}
      </p>
      {result.reason !== null && (
        <p className="sched-note">
          {t('schedule.result.reason')} <UntrustedText value={result.reason} />
        </p>
      )}
      {result.rules.length > 0 && (
        <>
          <h3>{t('schedule.result.rules')}</h3>
          <ul>
            {result.rules.map((rule) => (
              <li key={rule.rule_id}>
                <UntrustedText value={nameOf(rule.rule_id)} /> {bytes(rule.bytes)}
              </li>
            ))}
          </ul>
        </>
      )}
      {result.braked.length > 0 && (
        <>
          <h3>{t('schedule.result.braked')}</h3>
          <ul>
            {result.braked.map((rule) => (
              <li key={rule.rule_id}>
                <UntrustedText value={nameOf(rule.rule_id)} />{' '}
                {t('schedule.result.brakedDetail', {
                  planned: bytes(rule.planned_bytes),
                  reference: bytes(rule.reference_bytes),
                })}
              </li>
            ))}
          </ul>
        </>
      )}
      {result.warnings.length > 0 && (
        <>
          <h3>{t('schedule.result.warnings')}</h3>
          <ul>
            {result.warnings.map((warning, index) => (
              <li key={index}>
                <UntrustedText value={warning} />
              </li>
            ))}
          </ul>
        </>
      )}
      {result.lock_was_abandoned && (
        <p className="sched-note">{t('schedule.result.lockAbandoned')}</p>
      )}
    </div>
  );
}
