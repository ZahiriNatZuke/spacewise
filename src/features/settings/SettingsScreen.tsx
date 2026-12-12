import { useCallback, useEffect, useState } from 'react';

import { useApp, type SizeMode, type ThemeChoice } from '../../app/state';
import { Segmented } from '../../components/Segmented';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type Language, type MessageKey } from '../../i18n';
import type {
  DeleteLocalDataDto,
  IpcApi,
  SavedScansSizeDto,
  Settings,
  SettingsDto,
  UpdateInfoDto,
} from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { useColorPatterns } from '../../lib/color-patterns';
import { ExpertModeSection } from '../expert/ExpertModeSection';
import { SchedulePanel } from '../schedule';
import { UpdateDialog } from '../update/UpdateDialog';
import { reasonOf } from './errors';
import { ExclusionsSection } from './ExclusionsSection';
import { ModalDialog } from '../../components/ModalDialog';
import './settings.css';

const THEMES: readonly ThemeChoice[] = ['system', 'light', 'dark'];
const THEME_LABEL: Record<ThemeChoice, MessageKey> = {
  system: 'settings.theme.system',
  light: 'settings.theme.light',
  dark: 'settings.theme.dark',
};
const LANGUAGES: readonly Language[] = ['es', 'en'];
const SIZE_MODES: readonly SizeMode[] = ['disk', 'logical'];

type Load = { status: 'loading' } | { status: 'error' } | { status: 'ready'; dto: SettingsDto };
type CheckResult = 'idle' | 'checking' | 'upToDate' | 'disabled' | 'failed';

export function SettingsScreen() {
  const { api, state, setSizeMode, setTheme, forgetSaved } = useApp();
  // Se relee el tamaño de los escaneos guardados tras borrar los datos locales.
  const [savedEpoch, setSavedEpoch] = useState(0);
  const { t, lang, setLang } = useI18n();
  const [patterns, setPatterns] = useColorPatterns();
  const [load, setLoad] = useState<Load>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [check, setCheck] = useState<CheckResult>('idle');
  const [update, setUpdate] = useState<UpdateInfoDto | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [deleted, setDeleted] = useState<DeleteLocalDataDto | null>(null);

  const adopt = useCallback((dto: SettingsDto) => {
    setLoad({ status: 'ready', dto });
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
        // Los escaneos guardados se fueron con la carpeta de datos (REQ-085).
        forgetSaved();
        setSavedEpoch((n) => n + 1);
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
  const { settings, read_only, rejected, portable, keeps_scheduled, scheduling } = load.dto;
  const checkMessage: Partial<Record<CheckResult, MessageKey>> = {
    checking: 'settings.updates.checking',
    upToDate: 'settings.updates.upToDate',
    disabled: 'settings.updates.disabled',
    failed: 'settings.updates.failed',
  };

  /** El tema se aplica al momento; si el backend no lo guarda, vuelve al anterior. */
  const chooseTheme = async (theme: ThemeChoice) => {
    const previous = settings.theme;
    setTheme(theme);
    if (!(await save({ ...settings, theme }))) setTheme(previous);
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
        <Segmented
          label={t('language.label')}
          value={lang}
          onChange={setLang}
          options={LANGUAGES.map((code) => ({
            value: code,
            lang: code,
            label: t(code === 'es' ? 'language.es' : 'language.en'),
          }))}
        />
      </section>

      <section className="settings-section" aria-labelledby="settings-theme">
        <h2 id="settings-theme">{t('settings.theme.heading')}</h2>
        <p className="settings-hint">{t('settings.theme.hint')}</p>
        <Segmented
          labelledBy="settings-theme"
          value={state.theme}
          disabled={read_only}
          onChange={(choice) => void chooseTheme(choice)}
          options={THEMES.map((choice) => ({ value: choice, label: t(THEME_LABEL[choice]) }))}
        />
      </section>

      <section className="settings-section" aria-labelledby="settings-size">
        <h2 id="settings-size">{t('settings.size.heading')}</h2>
        <p className="settings-hint">{t('settings.size.hint')}</p>
        <Segmented
          labelledBy="settings-size"
          value={state.sizeMode}
          onChange={setSizeMode}
          options={SIZE_MODES.map((mode) => ({
            value: mode,
            label: t(mode === 'disk' ? 'settings.size.disk' : 'settings.size.logical'),
          }))}
        />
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

      <ExclusionsSection settings={settings} readOnly={read_only} save={save} />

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

      <SavedScansSection api={api} epoch={savedEpoch} onDeleted={forgetSaved} busy={deleting} />

      <ExpertModeSection />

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

      {(!portable || scheduling) && (
        <SchedulePanel
          api={api}
          drive={state.drive}
          scanId={state.readOnly?.scanId === state.scanId ? null : state.scanId}
        />
      )}

      {update !== null && <UpdateDialog info={update} onClose={() => setUpdate(null)} />}
    </div>
  );
}

/**
 * Cuánto ocupan los escaneos guardados de cada unidad y el botón para borrarlos (REQ-085). Borrarlos
 * no toca nada del disco analizado: solo los ficheros de Spacewise en la carpeta de datos.
 */
function SavedScansSection({
  api,
  epoch,
  onDeleted,
  busy,
}: {
  api: IpcApi;
  /** Cambia cuando otra acción (borrar los datos locales) pudo cambiar el tamaño. */
  epoch: number;
  onDeleted: () => void;
  busy: boolean;
}) {
  const { t, bytes } = useI18n();
  const [size, setSize] = useState<SavedScansSizeDto | 'error' | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);

  useEffect(() => {
    let alive = true;
    api.getSavedScansSize().then(
      (dto) => {
        if (alive) setSize(dto);
      },
      () => {
        if (alive) setSize('error');
      },
    );
    return () => {
      alive = false;
    };
  }, [api, epoch]);

  const remove = () => {
    setWorking(true);
    setError(null);
    setDone(false);
    api.deleteSavedScans().then(
      () => {
        setWorking(false);
        setDone(true);
        setSize({ files: 0, bytes: 0 });
        onDeleted();
      },
      (e: unknown) => {
        setWorking(false);
        setError(reasonOf(e));
        // Lo que sí se borró deja de contar.
        api.getSavedScansSize().then(setSize, () => undefined);
      },
    );
  };

  const empty = size !== null && size !== 'error' && size.files === 0;
  return (
    <section className="settings-section" aria-labelledby="settings-saved">
      <h2 id="settings-saved">{t('settings.saved.heading')}</h2>
      <p className="settings-hint">{t('settings.saved.hint')}</p>
      <div className="settings-row">
        <p className="settings-hint" role="status">
          {size === null
            ? t('settings.saved.reading')
            : size === 'error'
              ? t('settings.saved.readError')
              : size.files === 0
                ? t('settings.saved.none')
                : t('settings.saved.size', { count: size.files, size: bytes(size.bytes) })}
        </p>
        <button
          type="button"
          className="settings-button settings-button-danger"
          disabled={working || busy || empty}
          onClick={remove}
        >
          {working ? t('settings.saved.working') : t('settings.saved.delete')}
        </button>
      </div>
      {done && <p role="status">{t('settings.saved.deleted')}</p>}
      {error !== null && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('settings.saved.error', { reason: error })} />
        </p>
      )}
    </section>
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
