import { ProgressBar } from '../../components/ProgressBar';
import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import { driveDisplayName } from '../../lib/drive-label';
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
  // Solo lo que ejecuta una herramienta: mover carpetas a la Papelera no tiene nada que enseñar.
  const entries = run.outputs.flatMap((output) => {
    const command = plan?.preview?.items.find((i) => i.id === output.id)?.command;
    return command === undefined
      ? []
      : [{ ...output, tool: command.tool, command: command.command_line }];
  });
  const running = entries.some((e) => e.id === item?.id) ? item!.id : null;
  return (
    <div className="clean clean-wide" aria-busy="true">
      <h1 tabIndex={-1}>{t(toBin ? 'cleanup.run.toBin' : 'cleanup.run.cleaning', numbers)}</h1>
      <p role="status" aria-atomic="true">
        <UntrustedText value={candidate === undefined ? ruleId : ruleName(candidate, lang, t)} />
        {' · '}
        {drive}
        <span className="visually-hidden">{t('cleanup.run.of', numbers)}</span>
      </p>
      <ProgressBar
        label={t('cleanup.run.progress')}
        done={run.progress?.done ?? 0}
        total={run.progress?.total ?? 0}
      />
      {ruleId === UV_RULE && <p className="clean-steps">{t('cleanup.run.uvSlow')}</p>}
      <RunTerminal entries={entries} running={running} stepSince={run.stepSince} />
      <div className="clean-acts">
        <button
          type="button"
          aria-busy={run.stopping || undefined}
          onClick={() => {
            if (!run.stopping) cleanup.stop();
          }}
        >
          {t(run.stopping ? 'cleanup.run.stopping' : 'cleanup.run.stop')}
        </button>
        {run.stopping && <p role="status">{t('cleanup.run.stopText')}</p>}
      </div>
      <RunFeed
        finished={run.finished}
        nameOf={nameOf}
        stepSince={running === null ? run.stepSince : null}
      />
    </div>
  );
}
