import { useI18n } from '../../i18n';
import { useExpertMode } from './expert-mode';
import './expert.css';

/** Franja fija en todas las pantallas mientras el modo experto está encendido (REQ-090). */
export function ExpertBanner() {
  const { t } = useI18n();
  const expert = useExpertMode();
  if (expert === null || !expert.on) return null;
  return (
    <div className="expert-banner summary-strip" data-tone="warn" role="status">
      <svg viewBox="0 0 16 16" aria-hidden="true" className="expert-banner-icon">
        <path d="M8 2 14.5 13.5h-13zM8 6.5v3.5M8 11.5v.5" />
      </svg>
      <p>{t('expert.banner')}</p>
      <button
        type="button"
        className="btn btn-sm"
        disabled={expert.pending}
        onClick={() => void expert.setOn(false)}
      >
        {t('expert.turnOff')}
      </button>
    </div>
  );
}
