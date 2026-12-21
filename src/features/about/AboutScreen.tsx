import { useEffect, useState } from 'react';

import { useI18n } from '../../i18n';
import { useHelp } from '../help/help-context';
import type { AboutDto, IpcApi, LinkId } from '../../ipc/types';
import { SettingRow } from '../settings/SettingRow';
import { useUpdateCheck } from '../update/UpdateCheck';

/** Nombre a la vista; la dirección que se abre la pone el motor. */
const REPO = 'github.com/ZahiriNatZuke/spacewise';

/** Quién hace Spacewise, qué versión es y cómo escribirnos (REQ-010, REQ-011). */
export function AboutScreen({ api }: { api: IpcApi }) {
  const { t } = useI18n();
  const help = useHelp();
  const [about, setAbout] = useState<AboutDto | null>(null);
  const [failed, setFailed] = useState(false);
  const update = useUpdateCheck(api, 'about.checkUpdates');

  useEffect(() => {
    let alive = true;
    api.getAbout().then(
      (dto) => {
        if (alive) setAbout(dto);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api]);

  // La dirección la conoce solo el motor: de aquí sale un nombre de una lista cerrada.
  const open = (link: LinkId) => {
    setFailed(false);
    api.openLink(link).catch(() => setFailed(true));
  };

  return (
    <div className="about">
      <div className="settings-lines">
        <SettingRow
          level={2}
          id="about-version"
          title={t('about.version')}
          hint={
            about === null ? undefined : (
              // Versión y compilación se copian al avisar de un fallo (0.7.1).
              <span className="selectable">
                {t(about.install === 'portable' ? 'about.portable' : 'about.installed', {
                  version: about.version,
                })}
              </span>
            )
          }
          control={update.button}
        >
          {update.result}
        </SettingRow>
        <SettingRow
          level={2}
          id="about-windows"
          title={t('about.windows')}
          hint={
            about === null ? undefined : (
              <span className="selectable">
                {t('about.build', {
                  build: about.windows_build,
                  arch: about.arch.replace('x86_64', 'x64'),
                })}
              </span>
            )
          }
        />
        <SettingRow
          level={2}
          id="about-developer"
          title={t('about.developer')}
          hint="ZahiriNatZuke"
        />
        <SettingRow
          level={2}
          id="about-code"
          title={t('about.code')}
          hint={t('about.codeHint')}
          control={
            <button type="button" className="link-btn" onClick={() => open('repo')}>
              {REPO}
            </button>
          }
        />
        <SettingRow
          level={2}
          id="about-license"
          title={t('about.license')}
          hint="MIT"
          control={
            <button type="button" className="link-btn" onClick={() => open('license')}>
              {t('about.readLicense')}
            </button>
          }
        />
      </div>
      <section className="settings-group" data-current="true" aria-labelledby="about-help">
        <h2 id="about-help">{t('about.help')}</h2>
        <div className="settings-lines">
          <SettingRow
            id="about-guide"
            title={t('about.guide')}
            hint={t('about.guideHint')}
            control={
              <button type="button" onClick={() => help.open('index')}>
                {t('about.guideGo')}
              </button>
            }
          />
          <SettingRow
            id="about-bug"
            title={t('about.bug')}
            hint={t('about.bugHint')}
            control={
              <button type="button" onClick={() => open('bug')}>
                {t('about.bugGo')}
              </button>
            }
          />
          <SettingRow
            id="about-idea"
            title={t('about.idea')}
            hint={t('about.ideaHint')}
            control={
              <button type="button" onClick={() => open('idea')}>
                {t('about.ideaGo')}
              </button>
            }
          />
        </div>
        <p className="settings-hint about-note">{t('about.helpNote')}</p>
      </section>
      {failed && (
        <p role="alert" className="settings-error">
          {t('about.openFailed')}
        </p>
      )}
    </div>
  );
}
