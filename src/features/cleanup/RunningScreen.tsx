import { ProgressBar } from '../../components/ProgressBar';
import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import { driveDisplayName } from '../../lib/drive-label';
import { clock, useElapsed } from '../../lib/duration';
import { UntrustedText } from '../../lib/UntrustedText';
import { ruleName } from '../rule-name';
import { RunFeed } from './RunFeed';
import { RunTerminal } from './RunTerminal';
import { driveOfRun, planRows, type CleanupRun } from './session';

/** La caché de uv puede tener millones de archivos: la poda tarda minutos sin escribir nada. */
export const UV_RULE = 'uv-cache';

/** Por dónde va la limpieza: filas empezadas y cuántas son, o `null` si aún no empezó ninguna. */
export function runCount(run: CleanupRun): { at: number; total: number } | null {
  if (run.progress === null) return null;
  return {
    at: run.started.length,
    total: run.kind === 'admin' ? run.progress.total : planRows(run.plan.preview),
  };
}

/** Limpieza en marcha: qué se limpia, cuántas van y «Detener» (REQ-009). */
export function RunningScreen({ run }: { run: CleanupRun }) {
  const { cleanup } = useApp();
  const { t, lang, number } = useI18n();
  const count = runCount(run);
  const drive = <UntrustedText value={driveDisplayName(driveOfRun(run))} />;

  if (count === null) {
    // Antes del primer elemento puede haber un diálogo de Windows esperando respuesta.
    const asks =
      run.kind === 'admin' || run.plan.permanent.length > 0 || run.plan.drive.class === 'removable';
    return (
      <div className="clean clean-wide" aria-busy="true">
        <h1 tabIndex={-1}>
          {t('cleanup.run.starting')} {drive}
        </h1>
        <p role="status">{t(asks ? 'cleanup.run.asks' : 'cleanup.run.wait')}</p>
      </div>
    );
  }

  const plan = run.kind === 'plan' ? run.plan : null;
  const ruleId = run.progress?.rule_id ?? '';
  const item = plan?.preview?.items.find((i) => i.id === run.progress?.id);
  const candidate =
    run.kind === 'plan'
      ? run.plan.candidates.find((c) => c.id === item?.candidate_id)
      : run.candidates.find((c) => c.rule_id === ruleId);
  const toBin =
    item?.action === 'recycle' && plan !== null && !plan.permanent.includes(item.candidate_id);
  const numbers = { at: number(count.at), total: number(count.total) };
  const nameOf = (done: { id: number; rule_id: string }) => {
    if (run.kind === 'admin') {
      const c = run.candidates.find((x) => x.rule_id === done.rule_id);
      return c === undefined ? done.rule_id : ruleName(c, lang, t);
    }
    const planned = run.plan.preview?.items.find((i) => i.id === done.id);
    const c = run.plan.candidates.find((x) => x.id === planned?.candidate_id);
    return c === undefined ? done.rule_id : ruleName(c, lang, t);
  };
  // Solo si este paso lo ejecuta una herramienta: mover carpetas a la Papelera no enseña nada.
  const output = run.outputs.find((o) => o.id === item?.id);
  const entry =
    output === undefined || item?.command === undefined
      ? null
      : { ...output, tool: item.command.tool, command: item.command.command_line };
  return (
    <div className="clean clean-wide" aria-busy="true">
      {/* Fijo arriba: solo se desplaza la lista de lo que ya terminó. */}
      <div className="run-top">
        <header className="run-head">
          <div>
            <h1 tabIndex={-1}>
              {t(toBin ? 'cleanup.run.toBin' : 'cleanup.run.cleaning', numbers)}
            </h1>
            <p role="status" aria-atomic="true">
              <UntrustedText
                value={candidate === undefined ? ruleId : ruleName(candidate, lang, t)}
              />
              {' · '}
              {drive}
              <span className="visually-hidden">{t('cleanup.run.of', numbers)}</span>
            </p>
          </div>
          <button
            type="button"
            aria-busy={run.stopping || undefined}
            onClick={() => {
              if (!run.stopping) cleanup.stop();
            }}
          >
            {t(run.stopping ? 'cleanup.run.stopping' : 'cleanup.run.stop')}
          </button>
        </header>
        <ProgressBar
          label={t('cleanup.run.progress')}
          done={run.progress?.done ?? 0}
          total={run.progress?.total ?? 0}
        />
        <RunTimes step={run.stepSince} all={run.since} />
        {run.stopping && <p role="status">{t('cleanup.run.stopText')}</p>}
        {entry !== null && (
          <>
            <RunTerminal key={entry.id} entry={entry} />
            <p className="clean-steps">
              {ruleId === UV_RULE && `${t('cleanup.run.uvSlow')} `}
              {t('cleanup.terminal.figure')}
            </p>
          </>
        )}
      </div>
      <RunFeed finished={run.finished} nameOf={nameOf} />
    </div>
  );
}

/** Cuánto lleva este paso y cuánto la limpieza entera. */
function RunTimes({ step, all }: { step: number | null; all: number | null }) {
  const { t } = useI18n();
  const now = useElapsed(step);
  const total = useElapsed(all);
  if (now === null || total === null) return null;
  return (
    <dl className="run-times">
      <div>
        <dt>{t('cleanup.run.stepTime')}</dt>
        <dd className="num">{clock(now)}</dd>
      </div>
      <div>
        <dt>{t('cleanup.run.totalTime')}</dt>
        <dd className="num">{clock(Math.max(now, total))}</dd>
      </div>
    </dl>
  );
}
