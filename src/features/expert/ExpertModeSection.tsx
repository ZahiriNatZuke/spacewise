import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import { useExpertMode } from './expert-mode';

/** Sección de Ajustes del modo experto (REQ-090). Encenderlo pide la confirmación nativa. */
export function ExpertModeSection() {
  const { t } = useI18n();
  const expert = useExpertMode();
  if (expert === null) return null;
  return (
    <section className="settings-section" aria-labelledby="settings-expert">
      <h2 id="settings-expert">{t('expert.heading')}</h2>
      <label className="settings-check">
        <input
          type="checkbox"
          checked={expert.on}
          disabled={expert.pending}
          onChange={(event) => void expert.setOn(event.target.checked)}
        />
        {t('expert.toggle')}
      </label>
      <p className="settings-hint">{t('expert.hint')}</p>
      {expert.error?.kind === 'cancelled' && <p role="status">{t('expert.cancelled')}</p>}
      {expert.error?.kind === 'failed' && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('expert.error', { reason: expert.error.reason })} />
        </p>
      )}
    </section>
  );
}
