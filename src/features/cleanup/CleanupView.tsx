import { useEffect, useRef, useState } from 'react';

import { useApp } from '../../app/state';
import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import type { DriveDto } from '../../ipc/types';
import { SchedulePanel } from '../schedule';
import { ChooseScreen } from './ChooseScreen';
import { ResultsPanel } from './ResultsPanel';
import { ReviewScreen } from './ReviewScreen';
import { RunningScreen } from './RunningScreen';
import './cleanup.css';
import './feed.css';

type Step = 'choose' | 'schedule' | 'confirm' | 'running' | 'result';

/**
 * Limpieza, paso a paso: elegir, confirmar, limpiar y resultado. El paso sale del estado global, así
 * que salir de la pantalla y volver lo deja donde estaba (REQ-001).
 */
export function CleanupView({
  drive,
  onScanNow,
}: {
  drive: DriveDto | null;
  onScanNow: () => void;
}) {
  const { api, state } = useApp();
  const { t } = useI18n();
  const ref = useRef<HTMLDivElement>(null);
  const { run, plan } = state;
  // Programar es un desvío de «elegir»: al salir de la pantalla se olvida.
  const [scheduling, setScheduling] = useState(false);
  const step: Step =
    run !== null
      ? run.report === null
        ? 'running'
        : 'result'
      : plan !== null
        ? 'confirm'
        : scheduling
          ? 'schedule'
          : 'choose';

  // Al cambiar de paso, el foco va al título; al entrar en la pantalla, no se toca.
  const before = useRef(step);
  useEffect(() => {
    if (before.current === step) return;
    before.current = step;
    ref.current?.querySelector('h1')?.focus();
  }, [step]);

  let screen;
  if (run !== null) {
    screen = run.report === null ? <RunningScreen run={run} /> : <ResultsPanel run={run} />;
  } else if (plan !== null) {
    screen = <ReviewScreen plan={plan} />;
  } else if (scheduling) {
    screen = (
      <SchedulePanel
        api={api}
        drive={state.drive}
        scanId={state.readOnly?.scanId === state.scanId ? null : state.scanId}
        onBack={() => setScheduling(false)}
      />
    );
  } else if (drive === null) {
    screen = (
      <>
        <h1 className="visually-hidden">{t('view.cleanupTitle')}</h1>
        <StateMessage title={t('view.selectDrive')} />
      </>
    );
  } else {
    screen = (
      <ChooseScreen
        key={drive.letter}
        drive={drive}
        onScanNow={onScanNow}
        onSchedule={() => setScheduling(true)}
      />
    );
  }
  return (
    <div className="cleanup" data-step={step} ref={ref}>
      {screen}
    </div>
  );
}
