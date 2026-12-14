import { useApp } from '../../app/state';
import { useI18n } from '../../i18n';
import { driveDisplayName } from '../../lib/drive-label';
import { untrustedLabel } from '../../lib/untrusted-text';
import { runCount } from './RunningScreen';
import { resultOf } from './results-model';
import { driveOfRun, type CleanupRun } from './session';

/** Algo de lo elegido sigue en su sitio. */
function leftSomething(run: CleanupRun): boolean {
  if (run.report === null) return false;
  if (run.kind === 'admin')
    return run.report.items.some((i) => i.result !== 'done' && i.result !== 'nothing');
  return resultOf(run).rows.some((row) => row.state !== 'done');
}

/** Limpieza en marcha o ya terminada, vista desde cualquier otra pantalla (REQ-001). */
export function RunStrip() {
  const { state, setView } = useApp();
  const { t, number } = useI18n();
  const { run } = state;
  if (run === null || (state.view === 'cleanup' && state.cloud === null)) return null;
  const drive = untrustedLabel(driveDisplayName(driveOfRun(run)));
  const count = runCount(run);
  return (
    <div className="summary-strip run-strip" role="status">
      <span>
        {run.report !== null
          ? t(leftSomething(run) ? 'cleanup.run.stripPartly' : 'cleanup.run.stripDone', { drive })
          : count === null
            ? t('cleanup.run.strip', { drive })
            : t('cleanup.run.stripCount', {
                drive,
                at: number(count.at),
                total: number(count.total),
              })}
      </span>
      <button type="button" className="link-btn" onClick={() => setView('cleanup')}>
        {t(run.report === null ? 'cleanup.run.see' : 'cleanup.run.seeResult')}
      </button>
    </div>
  );
}
