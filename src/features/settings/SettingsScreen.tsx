import { useCallback, useEffect, useState, type ReactNode } from 'react';

import { useApp, type AccentChoice, type SizeMode, type ThemeChoice } from '../../app/state';
import { Segmented } from '../../components/Segmented';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import { isLanguage, LANGUAGES } from '../../i18n/languages';
import type {
  DeleteLocalDataDto,
  IpcApi,
  SavedScansSizeDto,
  Settings,
  SettingsDto,
} from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { useColorPatterns, usePatternsShown } from '../../lib/color-patterns';
import { ExpertModeSection } from '../expert/ExpertModeSection';
import { useUpdateCheck } from '../update/UpdateCheck';
import { useAppearance } from '../../app/appearance';
import { PrivacySection } from './PrivacySection';
import { reasonOf } from './errors';
import { GROUPS, useGroups, type Group } from './groups';
import { ApprovedToolsSection } from './ApprovedToolsSection';
import { ExclusionsSection } from './ExclusionsSection';
import { SettingRow } from './SettingRow';
import { ModalDialog } from '../../components/ModalDialog';
import './settings.css';

const THEMES: readonly ThemeChoice[] = ['system', 'light', 'dark'];
const THEME_LABEL: Record<ThemeChoice, MessageKey> = {
  system: 'settings.theme.system',
  light: 'settings.theme.light',
  dark: 'settings.theme.dark',
};
const ACCENTS: readonly AccentChoice[] = ['spacewise', 'windows'];
const MATERIALS: readonly Settings['material'][] = ['solid', 'mica', 'acrylic'];
const SIZE_MODES: readonly SizeMode[] = ['disk', 'logical'];

const GROUP_LABEL: Record<Group, MessageKey> = {
  general: 'settings.group.general',
  cleaning: 'settings.group.cleaning',
  privacy: 'settings.group.privacy',
  advanced: 'settings.group.advanced',
};

/** The control a setting was saved from: a rejection is shown next to it (REQ-047). */
type SaveAt = 'theme' | 'accent' | 'material' | 'exclusions' | 'updates';

type Load = { status: 'loading' } | { status: 'error' } | { status: 'ready'; dto: SettingsDto };

/** Un grupo de ajustes con su título; el índice de la izquierda lleva a él. */
function SettingsGroup({
  name,
  current,
  children,
}: {
  name: Group;
  current: boolean;
  children: ReactNode;
}) {
  const { t } = useI18n();
  const id = `settings-group-${name}`;
  return (
    <section
      className="settings-group"
      aria-labelledby={id}
      data-group={name}
      data-current={current || undefined}
    >
      <h2 id={id} tabIndex={-1}>
        {t(GROUP_LABEL[name])}
      </h2>
      <div className="settings-lines">{children}</div>
    </section>
  );
}

/** Todos los ajustes en una sola pantalla (0.4.2); el índice lleva a cada grupo y marca dónde estás. */
export function SettingsScreen() {
  const { api, state, setAccent, setSizeMode, setTheme, setView, forgetSaved } = useApp();
  const { all, group, goToGroup } = useGroups();
  // Se relee el tamaño de los escaneos guardados tras borrar los datos locales.
  const [savedEpoch, setSavedEpoch] = useState(0);
  const { t, lang, setLang } = useI18n();
  const [patterns, setPatterns] = useColorPatterns();
  // Con el contraste alto de Windows salen siempre: la casilla lo enseña y no se puede quitar.
  const patternsForced = usePatternsShown() && !patterns;
  const [load, setLoad] = useState<Load>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const [saveError, setSaveError] = useState<{ at: SaveAt; reason: string } | null>(null);
  const update = useUpdateCheck(api);
  const appearance = useAppearance(api);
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
  const save = async (settings: Settings, at: SaveAt): Promise<boolean> => {
    setSaveError(null);
    try {
      adopt(await api.setSettings({ ...settings, language: lang }));
      return true;
    } catch (e) {
      setSaveError({ at, reason: reasonOf(e) });
      return false;
    }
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
        api.getSettings().then(
          (dto) => {
            adopt(dto);
            setTheme(dto.settings.theme);
            setAccent(dto.settings.accent);
          },
          () => setLoad({ status: 'error' }),
        );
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
  const { settings, read_only, rejected, keeps_scheduled } = load.dto;
  const blocked = appearance?.blocked ?? null;
  const errorAt = (at: SaveAt) =>
    saveError?.at === at && (
      <p id={`settings-error-${at}`} role="alert" className="settings-error">
        <UntrustedText value={t('settings.saveError', { reason: saveError.reason })} />
      </p>
    );
  /** El tema se aplica al momento; si el backend no lo guarda, vuelve al anterior. */
  const chooseTheme = async (theme: ThemeChoice) => {
    const previous = settings.theme;
    setTheme(theme);
    if (!(await save({ ...settings, theme }, 'theme'))) setTheme(previous);
  };
  const chooseAccent = async (accent: AccentChoice) => {
    const previous = settings.accent;
    setAccent(accent);
    if (!(await save({ ...settings, accent }, 'accent'))) setAccent(previous);
  };

  return (
    <div className="settings-screen">
      {read_only && <p role="status">{t('settings.readOnly')}</p>}
      {rejected !== null && (
        <p role="alert" className="settings-error">
          <UntrustedText value={t('settings.fileRejected', { reason: rejected })} />
        </p>
      )}

      <div className="settings-groups">
        <nav className="settings-index" aria-label={t('settings.group.label')}>
          {GROUPS.map((key) => (
            <button
              key={key}
              type="button"
              aria-current={key === group ? 'true' : undefined}
              onClick={() => goToGroup(key)}
            >
              {t(GROUP_LABEL[key])}
            </button>
          ))}
        </nav>
        <div className="settings-all" ref={all}>
          <SettingsGroup name="general" current={group === 'general'}>
            <SettingRow
              id="settings-language"
              title={t('settings.language.heading')}
              control={
                <select
                  aria-label={t('language.label')}
                  value={lang}
                  onChange={(event) => {
                    if (isLanguage(event.target.value)) setLang(event.target.value);
                  }}
                >
                  {LANGUAGES.map(({ code, name }) => (
                    <option key={code} value={code} lang={code}>
                      {name}
                    </option>
                  ))}
                </select>
              }
            />
            <SettingRow
              id="settings-theme"
              title={t('settings.theme.heading')}
              hint={t('settings.theme.hint')}
              control={
                <Segmented
                  labelledBy="settings-theme"
                  value={state.theme}
                  disabled={read_only}
                  onChange={(choice) => void chooseTheme(choice)}
                  options={THEMES.map((choice) => ({
                    value: choice,
                    label: t(THEME_LABEL[choice]),
                  }))}
                />
              }
            >
              {errorAt('theme')}
            </SettingRow>
            <SettingRow
              id="settings-accent"
              title={t('settings.accent.heading')}
              hint={t('settings.accent.hint')}
              control={
                <Segmented
                  labelledBy="settings-accent"
                  value={settings.accent}
                  disabled={read_only}
                  onChange={(choice) => void chooseAccent(choice)}
                  options={ACCENTS.map((choice) => ({
                    value: choice,
                    label: t(`settings.accent.${choice}`),
                  }))}
                />
              }
            >
              {errorAt('accent')}
            </SettingRow>
            <SettingRow
              id="settings-material"
              title={t('settings.material.heading')}
              hint={t('settings.material.hint')}
              control={
                <Segmented
                  labelledBy="settings-material"
                  value={settings.material}
                  disabled={read_only}
                  onChange={(material) => void save({ ...settings, material }, 'material')}
                  options={MATERIALS.map((choice) => ({
                    value: choice,
                    label: t(`settings.material.${choice}`),
                  }))}
                />
              }
            >
              {errorAt('material')}
              {settings.material !== 'solid' && blocked !== null && (
                <p role="status" className="settings-hint">
                  {t(`settings.material.blocked.${blocked}`)}
                </p>
              )}
            </SettingRow>
            <SettingRow
              id="settings-patterns"
              title={t('settings.patterns.heading')}
              hint={t(patternsForced ? 'settings.patterns.forced' : 'settings.patterns.hint')}
              control={
                <input
                  type="checkbox"
                  aria-labelledby="settings-patterns"
                  checked={patterns || patternsForced}
                  disabled={patternsForced}
                  onChange={(event) => setPatterns(event.target.checked)}
                />
              }
            />
          </SettingsGroup>
          <SettingsGroup name="cleaning" current={group === 'cleaning'}>
            <ExclusionsSection
              settings={settings}
              readOnly={read_only}
              save={(next) => save(next, 'exclusions')}
              error={saveError?.at === 'exclusions' ? saveError.reason : null}
            />
            <ApprovedToolsSection api={api} epoch={savedEpoch} />
            <SettingRow
              id="settings-schedule"
              title={t('schedule.title')}
              hint={t('settings.schedule.hint')}
              control={
                <button type="button" onClick={() => setView('cleanup')}>
                  {t('settings.schedule.go')}
                </button>
              }
            />
          </SettingsGroup>
          <SettingsGroup name="privacy" current={group === 'privacy'}>
            <PrivacySection api={api} epoch={savedEpoch} />
            <SettingRow
              id="settings-updates"
              title={t('settings.updates.toggle')}
              hint={t('settings.updates.hint')}
              control={
                <>
                  <input
                    type="checkbox"
                    aria-labelledby="settings-updates"
                    checked={settings.updates_enabled}
                    disabled={read_only}
                    aria-invalid={saveError?.at === 'updates' || undefined}
                    aria-describedby={
                      saveError?.at === 'updates' ? 'settings-error-updates' : undefined
                    }
                    onChange={(event) =>
                      void save({ ...settings, updates_enabled: event.target.checked }, 'updates')
                    }
                  />
                  {update.button}
                </>
              }
            >
              {errorAt('updates')}
              {update.result}
            </SettingRow>
          </SettingsGroup>
          <SettingsGroup name="advanced" current={group === 'advanced'}>
            <SettingRow
              id="settings-size"
              title={t('settings.size.heading')}
              hint={t('settings.size.hint')}
              control={
                <Segmented
                  labelledBy="settings-size"
                  value={state.sizeMode}
                  onChange={setSizeMode}
                  options={SIZE_MODES.map((mode) => ({
                    value: mode,
                    label: t(mode === 'disk' ? 'settings.size.disk' : 'settings.size.logical'),
                  }))}
                />
              }
            />
            <ExpertModeSection />
            <SavedScansSection
              api={api}
              epoch={savedEpoch}
              onDeleted={forgetSaved}
              busy={deleting}
            />
            <SettingRow
              id="settings-data"
              title={t('settings.data.heading')}
              hint={t('settings.data.hint')}
              control={
                <button
                  type="button"
                  onClick={() => {
                    setDeleteError(null);
                    setConfirming(true);
                  }}
                >
                  {t('settings.data.delete')}
                </button>
              }
            />
          </SettingsGroup>
        </div>
      </div>

      {confirming && (
        <ModalDialog
          title={t('settings.data.confirmTitle')}
          onDismiss={deleting ? undefined : () => setConfirming(false)}
          actions={
            <>
              <button type="button" disabled={deleting} onClick={() => setConfirming(false)}>
                {t('settings.data.cancel')}
              </button>
              <button type="button" className="btn-danger" disabled={deleting} onClick={deleteData}>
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
            <button type="button" onClick={() => setDeleted(null)}>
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
  const [asking, setAsking] = useState(false);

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
        setAsking(false);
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
    <SettingRow
      id="settings-saved"
      title={t('settings.saved.heading')}
      hint={t('settings.saved.hint')}
      control={
        <button
          type="button"
          disabled={working || busy || empty}
          onClick={() => {
            setError(null);
            setAsking(true);
          }}
        >
          {t('settings.saved.delete')}
        </button>
      }
    >
      <p role="status">
        {done
          ? t('settings.saved.deleted')
          : size === null
            ? t('settings.saved.reading')
            : size === 'error'
              ? t('settings.saved.readError')
              : empty
                ? t('settings.saved.none')
                : t('settings.saved.size', { count: size.files, size: bytes(size.bytes) })}
      </p>
      {asking && (
        <ModalDialog
          title={t('settings.saved.confirmTitle')}
          onDismiss={working ? undefined : () => setAsking(false)}
          actions={
            <>
              <button type="button" disabled={working} onClick={() => setAsking(false)}>
                {t('settings.data.cancel')}
              </button>
              <button type="button" className="btn-danger" disabled={working} onClick={remove}>
                {working ? t('settings.saved.working') : t('settings.saved.confirm')}
              </button>
            </>
          }
        >
          <p>{t('settings.saved.confirmBody')}</p>
          {error !== null && (
            <p role="alert" className="settings-error">
              <UntrustedText value={t('settings.saved.error', { reason: error })} />
            </p>
          )}
        </ModalDialog>
      )}
    </SettingRow>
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
