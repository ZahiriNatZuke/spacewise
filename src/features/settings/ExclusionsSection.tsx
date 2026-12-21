import { useState, type FormEvent } from 'react';

import { useI18n } from '../../i18n';
import type { Settings } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { SettingRow } from './SettingRow';

/** Mismo tope que `MAX_EXCLUSIONS` en crates/rules/src/exclusions.rs. */
export const MAX_EXCLUSIONS = 100;

interface ExclusionsSectionProps {
  settings: Settings;
  readOnly: boolean;
  /** Guarda en el backend; `false` si lo rechazó (el motivo lo enseña la pantalla). */
  save: (settings: Settings) => Promise<boolean>;
}

/**
 * Exclusiones del usuario (REQ-097): rutas que se miden pero nunca se proponen para limpiar. El
 * backend valida y normaliza cada patrón al guardar; aquí solo se añaden y se quitan.
 */
export function ExclusionsSection({ settings, readOnly, save }: ExclusionsSectionProps) {
  const { t } = useI18n();
  const [draft, setDraft] = useState('');
  const [busy, setBusy] = useState(false);
  const list = settings.exclusions;
  const full = list.length >= MAX_EXCLUSIONS;

  const store = async (exclusions: string[]): Promise<boolean> => {
    setBusy(true);
    const ok = await save({ ...settings, exclusions });
    setBusy(false);
    return ok;
  };

  const add = async (event: FormEvent) => {
    event.preventDefault();
    const value = draft.trim();
    if (value === '' || full) return;
    if (await store([...list, value])) setDraft('');
  };

  return (
    <SettingRow
      id="settings-exclusions"
      tour="settings-keep"
      title={t('settings.exclusions.heading')}
      hint={t('settings.exclusions.hint')}
    >
      {list.length === 0 ? (
        <p className="settings-hint">{t('settings.exclusions.empty')}</p>
      ) : (
        <ul className="settings-list" aria-label={t('settings.exclusions.listLabel')}>
          {list.map((pattern, index) => (
            <li key={pattern}>
              <UntrustedText value={pattern} className="settings-path" selectable />
              <button
                type="button"
                className="link-btn"
                disabled={readOnly || busy}
                onClick={() => void store(list.filter((_, i) => i !== index))}
              >
                {t('settings.exclusions.remove')}
                <span className="visually-hidden">{` ${pattern}`}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <form className="settings-row" onSubmit={(event) => void add(event)}>
        <label className="settings-field settings-grow">
          {t('settings.exclusions.label')}
          <input
            type="text"
            value={draft}
            spellCheck={false}
            maxLength={512}
            placeholder={t('settings.exclusions.placeholder')}
            disabled={readOnly || busy || full}
            onChange={(event) => setDraft(event.target.value)}
          />
        </label>
        <button type="submit" disabled={readOnly || busy || full || draft.trim() === ''}>
          {t('settings.exclusions.add')}
        </button>
      </form>
      <details className="settings-help">
        <summary>{t('settings.exclusions.syntaxTitle')}</summary>
        <p className="settings-hint">{t('settings.exclusions.syntax')}</p>
      </details>
      <p className="settings-hint num" role="status">
        {full
          ? t('settings.exclusions.full', { max: MAX_EXCLUSIONS })
          : t('settings.exclusions.count', { count: list.length, max: MAX_EXCLUSIONS })}
      </p>
    </SettingRow>
  );
}
