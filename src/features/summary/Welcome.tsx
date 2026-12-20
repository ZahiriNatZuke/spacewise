import { useI18n } from '../../i18n';
import { untrustedLabel } from '../../lib/untrusted-text';
import type { DriveDto } from '../../ipc/types';

interface Props {
  /** The drive the first scan would read; none when no drive can be scanned. */
  drive: DriveDto | undefined;
  onScan: () => void;
  onLater: () => void;
  /** Absent while the tour cannot start. */
  onTour?: () => void;
  onGuide: () => void;
}

/** First start: what the app does, what it never touches, and the first scan. Shown once. */
export function Welcome({ drive, onScan, onLater, onTour, onGuide }: Props) {
  const { t } = useI18n();
  const name =
    drive === undefined
      ? ''
      : drive.label === undefined || drive.label === ''
        ? `${drive.letter}:`
        : `${drive.label} (${drive.letter}:)`;
  return (
    <section className="welcome" aria-labelledby="welcome-title">
      <h2 id="welcome-title" className="welcome-title">
        {t('welcome.title')}
      </h2>
      <p className="welcome-lead">{t('welcome.lead')}</p>
      <dl className="welcome-points">
        <div>
          <dt>{t('welcome.doesTitle')}</dt>
          <dd>{t('welcome.does')}</dd>
        </div>
        <div>
          <dt>{t('welcome.neverTitle')}</dt>
          <dd>{t('welcome.never')}</dd>
        </div>
        <div>
          <dt>{t('welcome.dataTitle')}</dt>
          <dd>{t('welcome.data')}</dd>
        </div>
      </dl>
      <div className="welcome-actions">
        {drive !== undefined && (
          <button type="button" className="btn btn-primary" onClick={onScan}>
            {t('welcome.scan', { drive: untrustedLabel(name) })}
          </button>
        )}
        <button type="button" className="btn" onClick={onLater}>
          {t('welcome.later')}
        </button>
        {onTour !== undefined && (
          <button type="button" className="btn" onClick={onTour}>
            {t('welcome.tour')}
          </button>
        )}
        <button type="button" className="link-btn" onClick={onGuide}>
          {t('welcome.guide')}
        </button>
      </div>
      <p className="welcome-note">{t('welcome.note')}</p>
    </section>
  );
}
