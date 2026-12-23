import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { FormEvent } from 'react';

import { ModalDialog } from '../../components/ModalDialog';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import {
  IpcError,
  type CandidateDto,
  type IpcApi,
  type PreviewItemDto,
  type ScheduledDto,
  type TaskResultDto,
  type Verification,
  type Weekday,
} from '../../ipc/types';
import { TimeField } from '../../components/TimeField';
import { UntrustedText } from '../../lib/UntrustedText';
import { ruleName } from '../rule-name';
import { LastResult, useResultSummary } from './LastResult';
import {
  buildInput,
  DEFAULT_FORM,
  formFromTask,
  nextRun,
  WEEKDAYS,
  type FormProblem,
  type FormValues,
} from './model';
import './schedule.css';

const DAY_LABEL: Record<Weekday, MessageKey> = {
  monday: 'schedule.day.monday',
  tuesday: 'schedule.day.tuesday',
  wednesday: 'schedule.day.wednesday',
  thursday: 'schedule.day.thursday',
  friday: 'schedule.day.friday',
  saturday: 'schedule.day.saturday',
  sunday: 'schedule.day.sunday',
};
const PROBLEM_LABEL: Record<FormProblem, MessageKey> = {
  time: 'schedule.problem.time',
  days: 'schedule.problem.days',
  factor: 'schedule.problem.factor',
  minGib: 'schedule.problem.minGib',
  runs: 'schedule.problem.runs',
  rules: 'schedule.problem.rules',
};
const VERIFICATION_LABEL: Record<Verification, MessageKey> = {
  verified: 'schedule.verification.verified',
  unknown: 'schedule.verification.unknown',
  untrusted: 'schedule.verification.untrusted',
  not_verified: 'schedule.verification.not_verified',
  blocked: 'schedule.verification.blocked',
};
const PAGE = 200;

/** Regla `seguro` que la tarea puede ejecutar, con lo que la vista previa dijo de ella. */
interface RuleOption {
  id: string;
  /** Candidato de esa regla: de él sale el nombre que se enseña. */
  head: CandidateDto;
  method: CandidateDto['method'];
  verification: Verification | null;
  previewBytes: number | null;
  /** Candidatos del análisis de esa regla: la vista previa que se aprueba al guardar en «Limpiar». */
  candidateIds: number[];
}

type Load =
  | { status: 'loading' }
  | { status: 'error'; detail: string }
  | { status: 'portable' }
  | { status: 'ready'; tasks: ScheduledDto[]; results: Record<string, TaskResultDto | null> };

function errorDetail(error: unknown): string {
  return error instanceof IpcError ? error.message : '';
}

/** El peor estado de verificación de una regla: lo que decide si corre desatendida (REQ-068). */
function worst(items: PreviewItemDto[]): Verification | null {
  const order: Verification[] = ['untrusted', 'blocked', 'unknown', 'not_verified', 'verified'];
  let found: Verification | null = null;
  for (const item of items) {
    const v = item.command?.verification;
    if (v === undefined) continue;
    if (found === null || order.indexOf(v) < order.indexOf(found)) found = v;
  }
  return found;
}

/** Every page of candidates: a safe rule can sit after the biggest ones (REQ-036). */
async function allCandidates(api: IpcApi, scanId: number): Promise<CandidateDto[]> {
  const items: CandidateDto[] = [];
  for (;;) {
    const page = await api.getRecommendations(scanId, items.length, PAGE);
    items.push(...page.items);
    if (page.items.length === 0 || items.length >= page.total) return items;
  }
}

async function loadRuleOptions(api: IpcApi, scanId: number): Promise<RuleOption[]> {
  const safe = (await allCandidates(api, scanId)).filter(
    (c) => c.risk === 'seguro' && c.actionability.kind === 'executable',
  );
  if (safe.length === 0) return [];
  let items: PreviewItemDto[] = [];
  try {
    items = (
      await api.buildPreview(
        scanId,
        safe.map((c) => c.id),
      )
    ).items;
  } catch {
    // Sin vista previa las reglas se ofrecen igual, sin estado de verificación ni tamaño de referencia.
  }
  const byRule = new Map<string, RuleOption>();
  for (const candidate of safe) {
    const known = byRule.get(candidate.rule_id);
    if (known !== undefined) {
      known.candidateIds.push(candidate.id);
      continue;
    }
    const mine = items.filter((i) => i.rule_id === candidate.rule_id);
    byRule.set(candidate.rule_id, {
      id: candidate.rule_id,
      head: candidate,
      method: candidate.method,
      verification: candidate.method === 'command' ? worst(mine) : null,
      previewBytes: mine.length === 0 ? null : mine.reduce((sum, i) => sum + i.size_on_disk, 0),
      candidateIds: [candidate.id],
    });
  }
  return [...byRule.values()];
}

/** Próxima ejecución: la del backend; si no la trae, se calcula con la frecuencia y la hora. */
function upcoming(task: ScheduledDto): Date {
  if (task.next_run !== null) {
    const parsed = new Date(task.next_run);
    if (!Number.isNaN(parsed.getTime())) return parsed;
  }
  return task.schedule === null ? new Date() : nextRun(task.schedule, new Date());
}

async function loadTasks(api: IpcApi): Promise<Load> {
  try {
    const tasks = await api.listScheduled();
    const results: Record<string, TaskResultDto | null> = {};
    for (const task of tasks) {
      try {
        results[task.id] = await api.getScheduledResult(task.id);
      } catch {
        results[task.id] = null;
      }
    }
    return { status: 'ready', tasks, results };
  } catch (error) {
    if (error instanceof IpcError && error.code === 'UnsupportedInPortable') {
      return { status: 'portable' };
    }
    return { status: 'error', detail: errorDetail(error) };
  }
}

export interface SchedulePanelProps {
  api: IpcApi;
  /** Letra del disco que escaneará la tarea nueva (`C`). */
  drive: string | null;
  /** Último análisis terminado: de él salen las reglas `seguro` y su estado de verificación. */
  scanId: number | null;
  onBack?: () => void;
}

/** Programar limpiezas, un paso de Limpieza (REQ-026). */
export function SchedulePanel({ api, drive, scanId, onBack }: SchedulePanelProps) {
  const { t, lang, dateTime, bytes } = useI18n();
  const summarize = useResultSummary();
  const [load, setLoad] = useState<Load>({ status: 'loading' });
  const [loaded, setLoaded] = useState<{ scanId: number; options: RuleOption[] } | null>(null);
  const options = loaded !== null && loaded.scanId === scanId ? loaded.options : [];
  const [editing, setEditing] = useState<'new' | string | null>(null);
  const [form, setForm] = useState<FormValues>(DEFAULT_FORM);
  const [problems, setProblems] = useState<FormProblem[]>([]);
  const [failure, setFailure] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [bannerOff, setBannerOff] = useState(false);
  const marked = useRef(new Set<string>());
  const section = useRef<HTMLElement>(null);
  const formTitle = useRef<HTMLHeadingElement>(null);
  // What gets the focus once the screen is idle again: a `data-focus` name (REQ-045).
  const pendingFocus = useRef<string | null>(null);

  useEffect(() => {
    if (editing !== null) formTitle.current?.focus();
  }, [editing]);

  useEffect(() => {
    const name = pendingFocus.current;
    if (name === null || busy) return;
    pendingFocus.current = null;
    const target =
      section.current?.querySelector<HTMLElement>(`[data-focus="${name}"]`) ??
      section.current?.querySelector<HTMLElement>('[data-tour="schedule-new"]') ??
      section.current?.querySelector<HTMLElement>('#sched-title');
    target?.focus();
  });

  const refresh = useCallback(async () => setLoad(await loadTasks(api)), [api]);

  useEffect(() => {
    let cancelled = false;
    loadTasks(api).then((next) => {
      if (!cancelled) setLoad(next);
    });
    return () => {
      cancelled = true;
    };
  }, [api]);

  useEffect(() => {
    if (scanId === null) return;
    let cancelled = false;
    loadRuleOptions(api, scanId).then(
      (found) => {
        if (!cancelled) setLoaded({ scanId, options: found });
      },
      () => {
        if (!cancelled) setLoaded({ scanId, options: [] });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [api, scanId]);

  const results = useMemo(() => (load.status === 'ready' ? load.results : {}), [load]);

  // Ver el resultado en pantalla lo marca como visto en el backend; aquí sigue con su distintivo
  // «sin ver» hasta que se vuelva a cargar el panel.
  useEffect(() => {
    for (const result of Object.values(results)) {
      // A run that has not finished is never marked: the final result keeps its `started_utc`.
      if (result === null || result.seen || result.outcome === 'started') continue;
      if (marked.current.has(result.task_id)) continue;
      marked.current.add(result.task_id);
      void (async () => {
        try {
          await api.markScheduledResultSeen(result.task_id);
        } catch {
          // Marcar como visto no es crítico: se reintenta en la próxima carga.
        }
      })();
    }
  }, [api, results]);

  const nameOf = (id: string) =>
    ruleName(options.find((o) => o.id === id)?.head ?? { rule_id: id }, lang, t);
  const head = (
    <header className="clean-head">
      <div>
        <h1 id="sched-title" data-focus="title" tabIndex={-1}>
          {t('schedule.title')}
        </h1>
        <p className="clean-meta">{t('schedule.intro')}</p>
      </div>
      {onBack !== undefined && (
        <button type="button" onClick={onBack}>
          {t('schedule.back')}
        </button>
      )}
    </header>
  );

  if (load.status === 'portable') {
    return (
      <section className="sched" aria-labelledby="sched-title">
        {head}
        <StateMessage title={t('schedule.portable')} />
      </section>
    );
  }

  const tasks = load.status === 'ready' ? load.tasks : [];

  const latest = Object.values(results)
    .filter((r): r is TaskResultDto => r !== null)
    .sort((a, b) => b.started_utc.localeCompare(a.started_utc))[0];

  const startNew = () => {
    setForm(DEFAULT_FORM);
    setProblems([]);
    setFailure(null);
    setEditing('new');
  };
  const startEdit = (task: ScheduledDto) => {
    setForm(formFromTask(task));
    setProblems([]);
    setFailure(null);
    setEditing(task.id);
  };
  const openerOf = (id: string) => (id === 'new' ? 'new' : `edit-${id}`);
  const close = () => {
    if (editing !== null) pendingFocus.current = openerOf(editing);
    setEditing(null);
    setProblems([]);
    setFailure(null);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (editing === null || busy) return;
    const target = formDrive;
    if (target === null) {
      setFailure(t('schedule.error.noDrive'));
      return;
    }
    const previous = tasks.find((x) => x.id === editing)?.preview_bytes ?? {};
    const reference = { ...previous };
    // The scan is of the selected drive: for a task of another one it says nothing.
    const scanned = target === drive ? options : [];
    for (const option of scanned) {
      if (option.previewBytes !== null) reference[option.id] = option.previewBytes;
    }
    const built = buildInput(form, target, reference);
    if ('problems' in built) {
      setProblems(built.problems);
      return;
    }
    setProblems([]);
    // «Limpiar» solo ejecuta lo que el usuario aprueba ahora: la vista previa de las reglas elegidas
    // en el análisis de esta sesión. El backend la resuelve por su id; nunca se envían rutas.
    const approve =
      built.input.mode === 'clean'
        ? scanned.filter((o) => form.rules.includes(o.id)).flatMap((o) => o.candidateIds)
        : [];
    if (built.input.mode === 'clean') {
      if (scanId === null || target !== drive) {
        setFailure(t('schedule.error.needScan'));
        return;
      }
      if (approve.length === 0) {
        setFailure(t('schedule.error.nothingToApprove'));
        return;
      }
    }
    setBusy(true);
    setFailure(null);
    // The button is disabled while saving, so the focus is given back to it if the form stays open.
    pendingFocus.current = 'save';
    try {
      let input = built.input;
      if (input.mode === 'clean' && scanId !== null) {
        const preview = await api.buildPreview(scanId, approve);
        if (preview.items.length === 0) {
          // Todas las reglas elegidas se saltaron (su herramienta no está): no hay nada que aprobar.
          setFailure(t('schedule.error.nothingToApprove'));
          return;
        }
        const approved: Record<string, number> = {};
        for (const item of preview.items) {
          approved[item.rule_id] = (approved[item.rule_id] ?? 0) + item.size_on_disk;
        }
        input = {
          ...input,
          plan_id: preview.plan_id,
          preview_bytes: { ...input.preview_bytes, ...approved },
        };
      }
      if (editing === 'new') await api.createScheduled(input);
      else await api.updateScheduled(editing, input);
      pendingFocus.current = openerOf(editing);
      setEditing(null);
      await refresh();
    } catch (error) {
      // «Cancelar» en la ventana de Windows que confirma una tarea que limpia: no es un fallo, el
      // formulario sigue abierto con lo escrito.
      if (error instanceof IpcError && error.code === 'Cancelled') return;
      setFailure(errorDetail(error) || t('schedule.error.save'));
    } finally {
      setBusy(false);
    }
  };

  const confirmDelete = async (taskId: string) => {
    setBusy(true);
    setFailure(null);
    try {
      await api.deleteScheduled(taskId);
      pendingFocus.current = 'title';
      setConfirmId(null);
      await refresh();
    } catch (error) {
      pendingFocus.current = `delete-${taskId}`;
      setConfirmId(null);
      setFailure(errorDetail(error) || t('schedule.error.delete'));
    } finally {
      setBusy(false);
    }
  };

  const toggle = <K extends 'days' | 'rules'>(key: K, value: FormValues[K][number]) => {
    setForm((f) => {
      const list = f[key] as string[];
      const next = list.includes(value) ? list.filter((x) => x !== value) : [...list, value];
      return { ...f, [key]: next } as FormValues;
    });
  };

  const formDrive =
    editing === 'new' ? drive : (tasks.find((x) => x.id === editing)?.target.charAt(0) ?? null);
  const ruleIds = [...new Set([...options.map((o) => o.id), ...form.rules])];
  const hasProblem = (p: FormProblem) => problems.includes(p);
  const brakeProblem = hasProblem('factor') || hasProblem('minGib') || hasProblem('runs');

  return (
    <section className="sched" aria-labelledby="sched-title" ref={section}>
      {head}

      {latest !== undefined && !bannerOff && (
        <div className="sched-banner" role="status">
          <p>
            <strong>{t('schedule.banner.title')}</strong> {summarize(latest)}
          </p>
          <button type="button" onClick={() => setBannerOff(true)}>
            {t('schedule.banner.dismiss')}
          </button>
        </div>
      )}

      {failure !== null && (
        <p className="sched-problem" role="alert">
          <UntrustedText value={failure} />
        </p>
      )}
      {load.status === 'loading' && <StateMessage kind="loading" title={t('schedule.loading')} />}
      {load.status === 'error' && (
        <StateMessage
          kind="error"
          title={t('schedule.loadError')}
          text={<UntrustedText value={load.detail} />}
          action={{ label: t('state.retry'), onClick: () => void refresh() }}
        />
      )}
      {load.status === 'ready' && tasks.length === 0 && editing === null && (
        <StateMessage
          title={t('schedule.empty')}
          action={{
            label: t('schedule.new'),
            onClick: startNew,
            disabled: busy,
            primary: true,
            tour: 'schedule-new',
          }}
        />
      )}

      {tasks.length > 0 && (
        <ul className="sched-list">
          {tasks.map((task) => (
            <li key={task.id} className="sched-task">
              <h2>
                <UntrustedText value={task.target} />{' '}
                {task.mode === 'clean' ? t('schedule.mode.clean') : t('schedule.mode.scanOnly')}
              </h2>
              <p>
                {task.schedule === null
                  ? t('schedule.missingTask')
                  : t('schedule.when', {
                      frequency: describe(task, t),
                      next: dateTime(upcoming(task)),
                    })}
              </p>
              {task.rules.length > 0 && (
                <p>
                  {t('schedule.rules')}{' '}
                  {task.rules.map((rule, i) => (
                    <span key={rule}>
                      {i > 0 && ', '}
                      <UntrustedText value={nameOf(rule)} />
                    </span>
                  ))}
                </p>
              )}
              {task.mode === 'clean' &&
                (task.approval === null ? (
                  <p className="sched-problem">{t('schedule.approval.missing')}</p>
                ) : (
                  <p>
                    {t('schedule.approval.summary', {
                      count: task.approval.items,
                      size: bytes(task.approval.bytes),
                    })}
                  </p>
                ))}
              <p>
                {task.brake.enabled
                  ? t('schedule.brake.summary', {
                      factor: task.brake.factor,
                      size: bytes(task.brake.min_bytes),
                      runs: task.brake.runs,
                    })
                  : t('schedule.brake.off')}
              </p>
              <h3>{t('schedule.result.title')}</h3>
              <LastResult result={results[task.id] ?? null} nameOf={nameOf} />
              <div className="sched-actions">
                <button
                  type="button"
                  data-focus={`edit-${task.id}`}
                  disabled={busy}
                  onClick={() => startEdit(task)}
                >
                  {t('schedule.edit')}
                </button>
                <button
                  type="button"
                  data-focus={`delete-${task.id}`}
                  disabled={busy}
                  onClick={() => setConfirmId(task.id)}
                >
                  {t('schedule.delete')}
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}

      {confirmId !== null && (
        <ModalDialog
          title={t('schedule.confirmTitle')}
          onDismiss={busy ? undefined : () => setConfirmId(null)}
          actions={
            <>
              <button type="button" disabled={busy} onClick={() => setConfirmId(null)}>
                {t('schedule.cancel')}
              </button>
              <button
                type="button"
                className="btn-danger"
                disabled={busy}
                onClick={() => void confirmDelete(confirmId)}
              >
                {t('schedule.confirmDelete')}
              </button>
            </>
          }
        >
          <p>{t('schedule.confirmText')}</p>
        </ModalDialog>
      )}

      {editing === null && load.status === 'ready' && tasks.length > 0 && (
        <button
          type="button"
          className="btn-primary"
          data-focus="new"
          disabled={busy}
          onClick={startNew}
        >
          {t('schedule.new')}
        </button>
      )}

      {editing !== null && (
        <form className="sched-form" onSubmit={(e) => void submit(e)} noValidate>
          <h2 ref={formTitle} tabIndex={-1}>
            {editing === 'new' ? t('schedule.formNew') : t('schedule.formEdit')}
          </h2>
          {formDrive !== null && (
            <p>
              {t('schedule.drive')} <UntrustedText value={`${formDrive}:`} />
            </p>
          )}

          {/* Cuándo y qué: columnas fijas, para que elegir una opción no cambie nada de sitio. */}
          <div className="sched-cols">
            <div className="sched-col">
              <fieldset>
                <legend>{t('schedule.frequency')}</legend>
                <label>
                  <input
                    type="radio"
                    name="frequency"
                    checked={form.frequency === 'daily'}
                    onChange={() => setForm({ ...form, frequency: 'daily' })}
                  />
                  {t('schedule.daily')}
                </label>
                <label>
                  <input
                    type="radio"
                    name="frequency"
                    checked={form.frequency === 'weekly'}
                    onChange={() => setForm({ ...form, frequency: 'weekly' })}
                  />
                  {t('schedule.weekly')}
                </label>
              </fieldset>

              {form.frequency === 'weekly' && (
                <fieldset aria-invalid={hasProblem('days')}>
                  <legend>{t('schedule.days')}</legend>
                  <div className="sched-days">
                    {WEEKDAYS.map((day) => (
                      <label key={day}>
                        <input
                          type="checkbox"
                          checked={form.days.includes(day)}
                          onChange={() => toggle('days', day)}
                        />
                        {t(DAY_LABEL[day])}
                      </label>
                    ))}
                  </div>
                </fieldset>
              )}

              <TimeField
                label={t('schedule.time')}
                value={form.time}
                invalid={hasProblem('time')}
                onChange={(time) => setForm((now) => ({ ...now, time }))}
              />
            </div>
            <div className="sched-col">
              <fieldset data-tour="schedule-mode">
                <legend>{t('schedule.mode.label')}</legend>
                <label>
                  <input
                    type="radio"
                    name="mode"
                    checked={form.mode === 'scan_only'}
                    onChange={() => setForm({ ...form, mode: 'scan_only' })}
                  />
                  {t('schedule.mode.scanOnly')}
                </label>
                <label>
                  <input
                    type="radio"
                    name="mode"
                    checked={form.mode === 'clean'}
                    onChange={() => setForm({ ...form, mode: 'clean' })}
                  />
                  {t('schedule.mode.clean')}
                </label>
                <p className="sched-note">{t('schedule.mode.help')}</p>
              </fieldset>

              <fieldset aria-invalid={hasProblem('rules')}>
                <legend>{t('schedule.rulesLegend')}</legend>
                {ruleIds.length === 0 && <p className="sched-note">{t('schedule.rulesNone')}</p>}
                {ruleIds.map((id) => {
                  const option = options.find((o) => o.id === id);
                  return (
                    <label key={id}>
                      <input
                        type="checkbox"
                        checked={form.rules.includes(id)}
                        onChange={() => toggle('rules', id)}
                      />
                      <UntrustedText value={nameOf(id)} />
                      {option?.method === 'command' && (
                        <span className="sched-note">
                          {' '}
                          {option.verification === null
                            ? t('schedule.verification.none')
                            : t(VERIFICATION_LABEL[option.verification])}
                        </span>
                      )}
                    </label>
                  );
                })}
                <p className="sched-note">{t('schedule.rulesHelp')}</p>
                {form.mode === 'clean' && (
                  <p className="sched-note">{t('schedule.approval.help')}</p>
                )}
              </fieldset>

              <fieldset>
                <legend>{t('schedule.brake.legend')}</legend>
                <label>
                  <input
                    type="checkbox"
                    checked={form.brakeEnabled}
                    onChange={(e) => setForm({ ...form, brakeEnabled: e.target.checked })}
                  />
                  {t('schedule.brake.enabled')}
                </label>
                {form.brakeEnabled && (
                  <details className="sched-tune" open={brakeProblem || undefined}>
                    <summary>{t('schedule.brake.tune')}</summary>
                    <div className="sched-tune-fields">
                      <label>
                        {t('schedule.brake.factor')}
                        <input
                          type="text"
                          inputMode="numeric"
                          value={form.factor}
                          aria-invalid={hasProblem('factor')}
                          onChange={(e) => setForm({ ...form, factor: e.target.value })}
                        />
                      </label>
                      <label>
                        {t('schedule.brake.minGib')}
                        <input
                          type="text"
                          inputMode="decimal"
                          value={form.minGib}
                          aria-invalid={hasProblem('minGib')}
                          onChange={(e) => setForm({ ...form, minGib: e.target.value })}
                        />
                      </label>
                      <label>
                        {t('schedule.brake.runs')}
                        <input
                          type="text"
                          inputMode="numeric"
                          value={form.runs}
                          aria-invalid={hasProblem('runs')}
                          onChange={(e) => setForm({ ...form, runs: e.target.value })}
                        />
                      </label>
                    </div>
                  </details>
                )}
                <p className="sched-note">{t('schedule.brake.help')}</p>
              </fieldset>
            </div>
          </div>

          {problems.length > 0 && (
            <ul className="sched-problem" role="alert">
              {problems.map((p) => (
                <li key={p}>{t(PROBLEM_LABEL[p])}</li>
              ))}
            </ul>
          )}

          <div className="sched-actions">
            <button type="submit" className="btn-primary" data-focus="save" disabled={busy}>
              {t('schedule.save')}
            </button>
            <button type="button" disabled={busy} onClick={close}>
              {t('schedule.cancel')}
            </button>
          </div>
        </form>
      )}
    </section>
  );
}

function describe(task: ScheduledDto, t: (key: MessageKey) => string): string {
  const s = task.schedule;
  if (s === null) return '';
  const time = `${String(s.hour).padStart(2, '0')}:${String(s.minute).padStart(2, '0')}`;
  if (s.kind === 'daily') return `${t('schedule.daily')} ${time}`;
  return `${s.days.map((d) => t(DAY_LABEL[d])).join(', ')} ${time}`;
}
