import { useEffect, useState } from 'react';

import { Segmented } from '../../components/Segmented';
import { useI18n } from '../../i18n';
import type { CrashPermission, CrashReportsDto, IpcApi } from '../../ipc/types';
import { SettingRow } from './SettingRow';

const PERMISSIONS: readonly CrashPermission[] = ['ask', 'always', 'never'];

/** Permiso para enviar informes de error (REQ-013). Sin servicio al que enviarlos, no sale. */
export function PrivacySection({ api, epoch }: { api: IpcApi; epoch: number }) {
  const { t } = useI18n();
  const [reports, setReports] = useState<CrashReportsDto | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    let stop: (() => void) | null = null;
    const adopt = (dto: CrashReportsDto) => {
      if (alive) setReports(dto);
    };
    // El aviso de un error puede responderse con esta pantalla detrás.
    api.onCrashPending(adopt).then(
      (fn) => {
        if (alive) stop = fn;
        else fn();
      },
      () => undefined,
    );
    api.getCrashReports().then(adopt, () => undefined);
    return () => {
      alive = false;
      stop?.();
    };
  }, [api, epoch]);

  if (reports === null || !reports.available) return null;
  const choose = (permission: CrashPermission) => {
    setFailed(false);
    api.setCrashPermission(permission).then(setReports, () => setFailed(true));
  };
  return (
    <SettingRow
      id="settings-crash"
      title={t('settings.crash.heading')}
      hint={t('settings.crash.hint')}
      control={
        <Segmented
          labelledBy="settings-crash"
          value={reports.permission}
          onChange={choose}
          options={PERMISSIONS.map((permission) => ({
            value: permission,
            label: t(`settings.crash.${permission}`),
          }))}
        />
      }
    >
      <details className="settings-what">
        <summary>{t('settings.crash.what')}</summary>
        <p className="settings-hint">{t('settings.crash.fields')}</p>
      </details>
      {!failed && !reports.saved && (
        <p role="status" className="settings-error">
          {t('settings.crash.session')}
        </p>
      )}
      {failed && (
        <p role="alert" className="settings-error">
          {t('settings.crash.failed')}
        </p>
      )}
    </SettingRow>
  );
}
