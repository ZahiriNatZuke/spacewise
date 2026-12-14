import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import { SettingRow } from '../settings/SettingRow';
import { useExpertMode } from './expert-mode';

/** Sección de Ajustes del modo experto (REQ-090). Encenderlo pide la confirmación nativa. */
export function ExpertModeSection() {
  const { t } = useI18n();
  const expert = useExpertMode();
  if (expert === null) return null;
  return (
    <SettingRow
      id="settings-expert"
      title={t('expert.heading')}
      hint={t('expert.hint')}
      control={
        <input
          type="checkbox"
          aria-label={t('expert.toggle')}
          checked={expert.on}
          disabled={expert.pending}
          onChange={(event) => void expert.setOn(event.target.checked)}
        />
      }
    >
      {expert.error?.kind === 'cancelled' && <p role="status">{t('expert.cancelled')}</p>}
      {expert.error?.kind === 'failed' && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('expert.error', { reason: expert.error.reason })} />
        </p>
      )}
    </SettingRow>
  );
}
