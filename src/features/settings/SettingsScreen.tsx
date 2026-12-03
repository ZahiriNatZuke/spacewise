import { useCallback, useEffect, useState } from 'react';

import { useApp, type SizeMode } from '../../app/state';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type Language, type MessageKey } from '../../i18n';
import type { DeleteLocalDataDto, Settings, SettingsDto, UpdateInfoDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { useColorPatterns } from '../../lib/color-patterns';
import { SchedulePanel } from '../schedule';
import { UpdateDialog } from '../update/UpdateDialog';
import { reasonOf } from './errors';
import { ModalDialog } from './ModalDialog';
import './settings.css';

const MARKERS = ['Projects', 'DriveD', 'SteamLibrary'] as const;
const MARKER_LABEL: Record<(typeof MARKERS)[number], MessageKey> = {
  Projects: 'settings.markers.Projects',
  DriveD: 'settings.markers.DriveD',
  SteamLibrary: 'settings.markers.SteamLibrary',
};
const LANGUAGES: readonly Language[] = ['es', 'en'];
const SIZE_MODES: readonly SizeMode[] = ['disk', 'logical'];

type Load = { status: 'loading' } | { status: 'error' } | { status: 'ready'; dto: SettingsDto };
type CheckResult = 'idle' | 'checking' | 'upToDate' | 'disabled' | 'failed';

export function SettingsScreen() {
  const { api, state, setSizeMode } = useApp();
  const { t, lang, setLang } = useI18n();
  const [patterns, setPatterns] = useColorPatterns();
  const [load, setLoad] = useState<Load>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [markerDraft, setMarkerDraft] = useState<Record<string, string>>({});
  const [markersSaved, setMarkersSaved] = useState(false);
  const [check, setCheck] = useState<CheckResult>('idle');
  const [update, setUpdate] = useState<UpdateInfoDto | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [deleted, setDeleted] = useState<DeleteLocalDataDto | null>(null);

  const adopt = useCallback((dto: SettingsDto) => {
    setLoad({ status: 'ready', dto });
    setMarkerDraft(dto.settings.markers);
  }, []);

  useEffect(() => {
    let cancelled = false;
    api.getSettings().then(
      (dto) => {
        if (!cancelled) adopt(dto);
      },
      () => {
        if (!cancelled) setLoad({ status: 'error' });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [api, adopt, attempt]);

  /** Guarda y adopta lo que devuelve el backend; si lo rechaza, enseña su motivo y no cambia nada. */
  const save = async (settings: Settings): Promise<boolean> => {
    setSaveError(null);
    try {
      adopt(await api.setSettings({ ...settings, language: lang }));
      return true;
    } catch (e) {
      setSaveError(reasonOf(e));
      return false;
    }
  };

  const checkNow = () => {
    setCheck('checking');
    api.checkForUpdate().then(
      (info) => {
        if (info.status === 'available') {
          setCheck('idle');
          setUpdate(info);
        } else {
          setCheck(
            info.status === 'disabled'
              ? 'disabled'
              : info.status === 'failed'
                ? 'failed'
                : 'upToDate',
          );
        }
      },
      () => setCheck('failed'),
    );
  };

  const deleteData = () => {
    setDeleting(true);
    setDeleteError(null);
    api.deleteLocalData().then(
      (result) => {
        setDeleting(false);
        setConfirming(false);
        setDeleted(result);
        // Los ajustes vuelven a los de fábrica: se leen de nuevo.
        api.getSettings().then(adopt, () => setLoad({ status: 'error' }));
      },
      (e: unknown) => {
        setDeleting(false);
        setDeleteError(reasonOf(e));
      },
    );
  };

  if (load.status === 'loading')
    return <StateMessage kind="loading" title={t('settings.loading')} />;
  if (load.status === 'error') {
    return (
      <StateMessage
        kind="error"
        title={t('settings.loadError')}
        action={{
          label: t('state.retry'),
          onClick: () => {
            setLoad({ status: 'loading' });
            setAttempt((n) => n + 1);
          },
        }}
      />
    );
  }
  const { settings, read_only, rejected, portable, keeps_scheduled } = load.dto;
  const checkMessage: Partial<Record<CheckResult, MessageKey>> = {
    checking: 'settings.updates.checking',
    upToDate: 'settings.updates.upToDate',
    disabled: 'settings.updates.disabled',
    failed: 'settings.updates.failed',
  };

  const saveMarkers = async () => {
    const markers: Record<string, string> = { ...settings.markers };
    for (const name of MARKERS) {
      const value = (markerDraft[name] ?? '').trim();
      if (value === '') delete markers[name];
      else markers[name] = value;
    }
    setMarkersSaved(false);
    if (await save({ ...settings, markers })) setMarkersSaved(true);
  };

  return (
    <div className="settings-screen">
      {read_only && <p role="status">{t('settings.readOnly')}</p>}
      {rejected !== null && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('settings.fileRejected', { reason: rejected })} />
        </p>
      )}
      {saveError !== null && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('settings.saveError', { reason: saveError })} />
        </p>
      )}

      <section className="settings-section" aria-labelledby="settings-language">
        <h2 id="settings-language">{t('settings.language.heading')}</h2>
        <div className="settings-row" role="group" aria-label={t('language.label')}>
          {LANGUAGES.map((code) => (
            <button
              key={code}
              type="button"
              className="settings-button"
              lang={code}
              aria-pressed={lang === code}
              onClick={() => setLang(code)}
            >
              {t(code === 'es' ? 'language.es' : 'language.en')}
            </button>
          ))}
        </div>
      </section>

      <section className="settings-section" aria-labelledby="settings-size">
        <h2 id="settings-size">{t('settings.size.heading')}</h2>
        <p className="settings-hint">{t('settings.size.hint')}</p>
        <div className="settings-row" role="group" aria-labelledby="settings-size">
          {SIZE_MODES.map((mode) => (
            <button
              key={mode}
              type="button"
              className="settings-button"
              aria-pressed={state.sizeMode === mode}
              onClick={() => setSizeMode(mode)}
            >
              {t(mode === 'disk' ? 'settings.size.disk' : 'settings.size.logical')}
            </button>
          ))}
        </div>
      </section>

      <section className="settings-section" aria-labelledby="settings-patterns">
        <h2 id="settings-patterns">{t('settings.patterns.heading')}</h2>
        <label className="settings-check">
          <input
            type="checkbox"
            checked={patterns}
            onChange={(event) => setPatterns(event.target.checked)}
          />
          {t('settings.patterns.label')}
        </label>
        <p className="settings-hint">{t('settings.patterns.hint')}</p>
      </section>

      <section className="settings-section" aria-labelledby="settings-markers">
        <h2 id="settings-markers">{t('settings.markers.heading')}</h2>
        <p className="settings-hint">{t('settings.markers.hint')}</p>
        {MARKERS.map((name) => (
          <label key={name} className="settings-field">
            {t('settings.markers.inputLabel', { name: t(MARKER_LABEL[name]) })}
            <input
              type="text"
              value={markerDraft[name] ?? ''}
              placeholder={t('settings.markers.placeholder')}
              disabled={read_only}
              onChange={(event) => {
                setMarkersSaved(false);
                setMarkerDraft({ ...markerDraft, [name]: event.target.value });
              }}
            />
          </label>
        ))}
        <div className="settings-row">
          <button
            type="button"
            className="settings-button"
            disabled={read_only}
            onClick={() => void saveMarkers()}
          >
            {t('settings.markers.save')}
          </button>
          {markersSaved && <span role="status">{t('settings.markers.saved')}</span>}
        </div>
      </section>

      <section className="settings-section" aria-labelledby="settings-updates">
        <h2 id="settings-updates">{t('settings.updates.heading')}</h2>
        <label className="settings-check">
          <input
            type="checkbox"
            checked={settings.updates_enabled}
            disabled={read_only}
            onChange={(event) => void save({ ...settings, updates_enabled: event.target.checked })}
          />
          {t('settings.updates.toggle')}
        </label>
        <p className="settings-hint">{t('settings.updates.hint')}</p>
        <div className="settings-row">
          <button
            type="button"
            className="settings-button"
            disabled={check === 'checking'}
            onClick={checkNow}
          >
            {t('settings.updates.checkNow')}
          </button>
          {checkMessage[check] !== undefined && (
            <span role="status">{t(checkMessage[check] as MessageKey)}</span>
          )}
        </div>
      </section>

      <section className="settings-section" aria-labelledby="settings-data">
        <h2 id="settings-data">{t('settings.data.heading')}</h2>
        <p className="settings-hint">{t('settings.data.hint')}</p>
        <div className="settings-row">
          <button
            type="button"
            className="settings-button settings-button-danger"
            onClick={() => {
              setDeleteError(null);
              setConfirming(true);
            }}
          >
            {t('settings.data.delete')}
          </button>
        </div>
      </section>

      {confirming && (
        <ModalDialog
          title={t('settings.data.confirmTitle')}
          onDismiss={deleting ? undefined : () => setConfirming(false)}
          actions={
            <>
              <button
                type="button"
                className="settings-button"
                disabled={deleting}
                onClick={() => setConfirming(false)}
              >
                {t('settings.data.cancel')}
              </button>
              <button
                type="button"
                className="settings-button settings-button-danger"
                disabled={deleting}
                onClick={deleteData}
              >
                {deleting ? t('settings.data.working') : t('settings.data.confirm')}
              </button>
            </>
          }
        >
          <p>{t('settings.data.confirmBody')}</p>
          <p>
            {t(keeps_scheduled ? 'settings.data.confirmTasksKept' : 'settings.data.confirmTasks')}
          </p>
          {deleteError !== null && (
            <p role="alert" className="settings-error">
              <UntrustedText value={t('settings.data.error', { reason: deleteError })} />
            </p>
          )}
        </ModalDialog>
      )}

      {deleted !== null && (
        <ModalDialog
          title={t('settings.data.resultHeading')}
          onDismiss={() => setDeleted(null)}
          actions={
            <button type="button" className="settings-button" onClick={() => setDeleted(null)}>
              {t('settings.data.close')}
            </button>
          }
        >
          <p>{t('settings.data.files', { count: deleted.removed_files })}</p>
          <p>{t('settings.data.dirs', { count: deleted.removed_dirs })}</p>
          {deleted.failed_count > 0 && (
            <FailedList
              heading={t('settings.data.failed', { count: deleted.failed_count })}
              items={deleted.failed}
            />
          )}
          {keeps_scheduled ? (
            <p>{t('settings.data.tasksKept')}</p>
          ) : (
            <p>{t('settings.data.tasksRemoved', { count: deleted.tasks_removed })}</p>
          )}
          {deleted.tasks_failed_count > 0 && (
            <FailedList
              heading={t('settings.data.tasksFailed', { count: deleted.tasks_failed_count })}
              items={deleted.tasks_failed}
            />
          )}
        </ModalDialog>
      )}

      {!portable && <SchedulePanel api={api} drive={state.drive} scanId={state.scanId} />}

      {update !== null && <UpdateDialog info={update} onClose={() => setUpdate(null)} />}
    </div>
  );
}

function FailedList({ heading, items }: { heading: string; items: string[] }) {
  return (
    <div role="alert">
      <p>{heading}</p>
      <ul>
        {items.map((item, index) => (
          <li key={`${index}-${item}`}>
            <UntrustedText value={item} />
          </li>
        ))}
      </ul>
    </div>
  );
}
