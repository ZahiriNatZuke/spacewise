import { driveDisplayName } from '../../lib/drive-label';
import { useEffect, useRef, useState } from 'react';

import { useI18n } from '../../i18n';
import { IpcError } from '../../ipc/types';
import type {
  CandidateDto,
  CleanReportDto,
  DriveDto,
  IpcApi,
  PreviewDto,
  PreviewItemDto,
} from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { ruleLoses, ruleName } from '../rule-name';
import {
  copyText,
  isBlocked,
  needsApproval,
  permanentOffered,
  reasonText,
  SHADER_CACHE_RULES,
} from './cleanup-model';
import { ModalDialog } from '../../components/ModalDialog';
import './review.css';

interface ReviewScreenProps {
  api: IpcApi;
  preview: PreviewDto;
  /** Escaneo del plan: hace falta para rehacer el plan sin las limpiezas que se desmarquen. */
  scanId?: number;
  candidates: ReadonlyMap<number, CandidateDto>;
  /** Disco del escaneo, para «Después de limpiar, C: tendrá…»; `null` si no se conoce. */
  drive: DriveDto | null;
  /** A dónde lleva «Volver»: la lista de Limpieza (por defecto) o el Resumen, si la revisión vino de allí. */
  backTo?: 'list' | 'summary';
  onBack: () => void;
  onDone: (report: CleanReportDto) => void;
}

type Destination = 'recycle' | 'tool' | 'permanent';

/** Rutas que se ven de entrada en cada tarjeta; el resto, en «Ver la lista completa». */
const VISIBLE_ROWS = 3;

interface RuleGroup {
  ruleId: string;
  items: PreviewItemDto[];
  candidate: CandidateDto | undefined;
}

function groupByRule(
  items: readonly PreviewItemDto[],
  candidates: ReadonlyMap<number, CandidateDto>,
): RuleGroup[] {
  const groups = new Map<string, RuleGroup>();
  for (const item of items) {
    let group = groups.get(item.rule_id);
    if (group === undefined) {
      group = { ruleId: item.rule_id, items: [], candidate: candidates.get(item.candidate_id) };
      groups.set(item.rule_id, group);
    }
    group.items.push(item);
  }
  for (const group of groups.values()) {
    group.items.sort((a, b) => b.size_on_disk - a.size_on_disk);
  }
  return [...groups.values()];
}

function GuideCommand({ text }: { text: string }) {
  const { t } = useI18n();
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  return (
    <div className="review-guide-cmd">
      <TerminalIcon />
      <code>
        <UntrustedText value={text} />
      </code>
      <button
        type="button"
        onClick={() => void copyText(text).then((ok) => setState(ok ? 'copied' : 'failed'))}
      >
        {t('cleanup.copy')}
      </button>
      {state !== 'idle' && (
        <span role="status" className="review-guide-state">
          {t(state === 'copied' ? 'cleanup.copied' : 'cleanup.copyFailed')}
        </span>
      )}
    </div>
  );
}

function TerminalIcon() {
  return (
    <svg className="review-icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.5 4.5 6 8l-3.5 3.5M7.5 12h6" />
    </svg>
  );
}

function BinIcon() {
  return (
    <svg className="review-icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5" />
    </svg>
  );
}

/**
 * Pantalla «Revisar limpieza» (maqueta limpieza.html): una tarjeta por regla y el panel «Se
 * liberarán». Aquí no se borra nada por sí solo: `run_cleanup` solo se llama desde el botón
 * principal, la Papelera es el destino por defecto y el borrado definitivo pasa por un primer
 * diálogo con la lista y después por el diálogo nativo del backend (REQ-050).
 */
export function ReviewScreen({
  api,
  preview: base,
  scanId,
  candidates,
  drive,
  backTo = 'list',
  onBack,
  onDone,
}: ReviewScreenProps) {
  const { t, lang, bytes, number } = useI18n();
  // Por candidato, no por posición en el plan: al desmarcar una limpieza el plan se rehace y las
  // posiciones cambian, y la marca de «Para siempre» caería en otra.
  const [permanent, setPermanent] = useState<ReadonlySet<number>>(new Set());
  const [approved, setApproved] = useState<ReadonlySet<number>>(new Set());
  // La orden de limpieza debe coincidir con el plan (REQ-050): desmarcar una limpieza rehace el plan.
  const [excluded, setExcluded] = useState<ReadonlySet<string>>(new Set());
  const [plan, setPlan] = useState<PreviewDto | null>(base);
  const [rebuilding, setRebuilding] = useState(false);
  const rebuildSeq = useRef(0);
  const [listOf, setListOf] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [working, setWorking] = useState(false);
  const [step, setStep] = useState<'main' | 'permanent'>('main');
  const [message, setMessage] = useState<string | null>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    titleRef.current?.focus();
  }, []);

  useEffect(() => {
    let alive = true;
    api.getCleanupBusy().then(
      (value) => {
        if (alive) setBusy(value);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api]);

  const groups = groupByRule(base.items, candidates);
  const skipped = base.skipped ?? [];
  // Lo que no se va a limpiar se dice al entrar, no al terminar (0.3.1, REQ-003).
  const stopped = base.items.filter((item) => isBlocked(item.command));
  const stoppedBytes = stopped.reduce((sum, item) => sum + item.size_on_disk, 0);
  const runnable = (plan?.items ?? []).filter(
    (item) => !isBlocked(item.command) && !excluded.has(item.rule_id),
  );
  const shaders = runnable.some((item) => SHADER_CACHE_RULES.has(item.rule_id));
  const pending = runnable.filter(
    (item) => needsApproval(item.command) && !approved.has(item.candidate_id),
  );
  const permanentItems = runnable.filter((item) => permanent.has(item.candidate_id));
  const canConfirm =
    !busy && !working && !rebuilding && runnable.length > 0 && pending.length === 0;

  const inPlan = (item: PreviewItemDto): PreviewItemDto | undefined =>
    plan?.items.find((i) => i.candidate_id === item.candidate_id);

  const destinationOf = (item: PreviewItemDto): Destination =>
    item.action === 'command' ? 'tool' : permanent.has(item.candidate_id) ? 'permanent' : 'recycle';

  const totals: Record<Destination, number> = { recycle: 0, tool: 0, permanent: 0 };
  for (const item of runnable) totals[destinationOf(item)] += item.size_on_disk;
  const total = totals.recycle + totals.tool + totals.permanent;
  const cleanups = groups.filter(
    (g) => !excluded.has(g.ruleId) && g.items.some((i) => !isBlocked(i.command)),
  ).length;
  const guides = [...candidates.values()].filter(
    (c) => c.actionability.kind === 'guide' && c.guide_text !== undefined,
  );

  const fail = (error: unknown) => {
    if (error instanceof IpcError && error.code === 'Cancelled') {
      setMessage(t('cleanup.results.cancelledNothing'));
    } else if (error instanceof IpcError && error.code === 'Busy') {
      setBusy(true);
      setMessage(t('cleanup.results.busy'));
    } else {
      setMessage(error instanceof Error ? error.message : String(error));
    }
    setStep('main');
  };

  const run = async (action: () => Promise<CleanReportDto>) => {
    setWorking(true);
    setMessage(null);
    try {
      onDone(await action());
    } catch (error) {
      fail(error);
    } finally {
      setWorking(false);
    }
  };

  const approve = async (id: number) => {
    const item = plan?.items.find((i) => i.candidate_id === id);
    if (plan === null || item === undefined || rebuilding) return;
    setMessage(null);
    try {
      await api.confirmUnknownTool(plan.plan_id, item.id);
      setApproved((prev) => new Set(prev).add(id));
    } catch (error) {
      if (error instanceof IpcError && error.code === 'Cancelled') {
        setMessage(t('cleanup.preview.approveCancelled'));
      } else {
        fail(error);
      }
    }
  };

  const doRun = () =>
    run(() =>
      api.runCleanup(
        plan!.plan_id,
        runnable.map((item) => item.id),
        permanentItems.map((item) => item.id),
      ),
    );

  /** El selector de la tarjeta vale para todas sus rutas que admiten borrado definitivo. */
  const setGroupPermanent = (ids: readonly number[], on: boolean) =>
    setPermanent((prev) => {
      const next = new Set(prev);
      for (const id of ids) {
        if (on) next.add(id);
        else next.delete(id);
      }
      return next;
    });

  /** Marca o desmarca una limpieza entera: el plan se rehace solo con las que quedan marcadas. */
  const setIncluded = (ruleId: string, on: boolean) => {
    const next = new Set(excluded);
    if (on) next.delete(ruleId);
    else next.add(ruleId);
    setExcluded(next);
    setMessage(null);
    const kept = [
      ...new Set(base.items.filter((i) => !next.has(i.rule_id)).map((i) => i.candidate_id)),
    ];
    const seq = ++rebuildSeq.current;
    if (kept.length === 0 || scanId === undefined) {
      setPlan(kept.length === 0 ? null : base);
      setRebuilding(false);
      return;
    }
    setRebuilding(true);
    api.buildPreview(scanId, kept).then(
      (built) => {
        if (seq !== rebuildSeq.current) return;
        setPlan(built);
        setApproved(new Set());
        setRebuilding(false);
      },
      (error: unknown) => {
        if (seq !== rebuildSeq.current) return;
        setRebuilding(false);
        fail(error);
      },
    );
  };

  const destLabel = (dest: Destination) =>
    t(
      dest === 'tool'
        ? 'cleanup.review.destTool'
        : dest === 'permanent'
          ? 'cleanup.review.destPermanent'
          : 'cleanup.review.destRecycle',
    );

  const filesText = (count: number) =>
    count === 1
      ? t('cleanup.review.filesOne')
      : t('cleanup.review.files', { count: number(count) });

  const renderGroup = (group: RuleGroup) => {
    const name = group.candidate === undefined ? group.ruleId : ruleName(group.candidate, lang, t);
    const loses = group.candidate === undefined ? null : ruleLoses(group.candidate, lang, t);
    const size = group.items.reduce((sum, item) => sum + item.size_on_disk, 0);
    const files = [...new Set(group.items.map((item) => item.candidate_id))].reduce(
      (sum, id) => sum + (candidates.get(id)?.files ?? 0),
      0,
    );
    const commands = group.items.filter((item) => item.command !== undefined);
    const paths = group.items.filter((item) => item.command === undefined);
    const offered = paths
      .filter((item) => permanentOffered(item, candidates.get(item.candidate_id)))
      .map((item) => item.candidate_id);
    const groupPermanent = offered.length > 0 && offered.every((id) => permanent.has(id));
    const shown = paths.slice(0, VISIBLE_ROWS);
    // «y N archivos más»: los archivos de la regla que no salen en las rutas visibles.
    const more = files > shown.length ? files - shown.length : paths.length - shown.length;
    const off = excluded.has(group.ruleId);
    const headId = `review-rule-${group.ruleId}`;

    let method;
    if (paths.length === 0) {
      method = (
        <span className="review-method-fixed">
          <TerminalIcon />
          {t('cleanup.review.byTool')}
        </span>
      );
    } else if (offered.length > 0) {
      method = (
        <div
          className="review-seg"
          role="radiogroup"
          aria-label={t('cleanup.review.method', { name: untrustedLabel(name) })}
        >
          <label className="review-seg-opt" data-checked={groupPermanent ? 'false' : 'true'}>
            <input
              type="radio"
              name={`dest-${group.ruleId}`}
              checked={!groupPermanent}
              onChange={() => setGroupPermanent(offered, false)}
            />
            {t('cleanup.review.segRecycle')}
          </label>
          <label
            className="review-seg-opt review-seg-perm"
            data-checked={groupPermanent ? 'true' : 'false'}
          >
            <input
              type="radio"
              name={`dest-${group.ruleId}`}
              checked={groupPermanent}
              onChange={() => setGroupPermanent(offered, true)}
            />
            {t('cleanup.review.segPermanent')}
          </label>
        </div>
      );
    } else {
      method = (
        <span className="review-method-fixed">
          <BinIcon />
          {t('cleanup.review.toRecycle')}
        </span>
      );
    }

    return (
      <li key={group.ruleId} className="review-card" data-excluded={off ? 'true' : 'false'}>
        <div className="review-card-head">
          <input
            type="checkbox"
            className="review-chk"
            checked={!off}
            disabled={working || scanId === undefined}
            aria-label={t('cleanup.review.include', { name: untrustedLabel(name) })}
            onChange={() => setIncluded(group.ruleId, off)}
          />
          <i
            className="review-sw"
            data-category={group.candidate?.category ?? 'other'}
            aria-hidden="true"
          />
          <div className="review-card-what">
            <h2 id={headId} className="review-card-name">
              <UntrustedText value={name} />
            </h2>
            <p className="review-card-loses">
              {t('cleanup.loses')}
              {':'} {loses === null ? t('summary.losesUnknown') : <UntrustedText value={loses} />}
            </p>
          </div>
          <div className="review-card-method">{method}</div>
          <span className="review-card-size num">{bytes(size)}</span>
        </div>
        {commands.map((item) => {
          // La del plan vigente: al rehacerlo, una herramienta ya aprobada llega verificada.
          const command = (inPlan(item) ?? item).command!;
          const blocked = isBlocked(command);
          return (
            <div key={item.id} className="review-cmd" data-blocked={blocked ? 'true' : 'false'}>
              <div className="review-cmd-line">
                <TerminalIcon />
                <code className="review-cmd-text">
                  <UntrustedText value={command.command_line} />
                </code>
                {files > 0 && paths.length === 0 && (
                  <span className="review-cmd-files num">{filesText(files)}</span>
                )}
              </div>
              <p className="review-cmd-check" role={blocked ? 'alert' : undefined}>
                {t(`cleanup.preview.verification.${command.verification}`)}
              </p>
              {command.reason !== undefined && (
                <p className="review-cmd-check">
                  {t('cleanup.preview.reason')}
                  {':'}{' '}
                  <UntrustedText
                    value={
                      command.reasons !== undefined && command.reasons.length > 0
                        ? command.reasons.map((r) => reasonText(t, r)).join('; ')
                        : command.reason
                    }
                  />
                </p>
              )}
              {command.sha256 !== undefined && (
                <p className="review-cmd-check">
                  {t('cleanup.preview.sha')}
                  {':'} <UntrustedText value={command.sha256} />
                </p>
              )}
              {needsApproval(command) &&
                (approved.has(item.candidate_id) ? (
                  <p className="review-cmd-check">{t('cleanup.preview.approved')}</p>
                ) : (
                  <div>
                    <button type="button" onClick={() => void approve(item.candidate_id)}>
                      {t('cleanup.preview.approve')}
                    </button>
                  </div>
                ))}
            </div>
          );
        })}
        {paths.length > 0 && (
          <div className="review-rows">
            <ul className="review-row-list">
              {shown.map((item) => {
                const dest = destinationOf(item);
                return (
                  <li key={item.id} className="review-row" data-excluded={off}>
                    <span />
                    <span className="review-row-path">
                      <UntrustedText value={item.path} />
                    </span>
                    <span className="review-row-size num">{bytes(item.size_on_disk)}</span>
                    <span className="review-row-dest" data-dest={dest}>
                      <BinIcon />
                      {off ? t('cleanup.review.destSkipped') : destLabel(dest)}
                    </span>
                  </li>
                );
              })}
            </ul>
            {(more > 0 || paths.length > VISIBLE_ROWS) && (
              <p className="review-more">
                {more > 0 && (
                  <>
                    {t('cleanup.review.more', { count: number(more) })}
                    {' · '}
                  </>
                )}
                <button
                  type="button"
                  className="review-link"
                  aria-haspopup="dialog"
                  onClick={() => setListOf(group.ruleId)}
                >
                  {t('cleanup.review.showAll')}
                </button>
              </p>
            )}
          </div>
        )}
      </li>
    );
  };

  const percent = (value: number) => (total > 0 ? (value / total) * 100 : 0);
  const freedNow = totals.tool + totals.permanent;
  const freeAfter = drive === null ? 0 : Math.min(drive.total_bytes, drive.free_bytes + freedNow);
  const usedAfter = drive === null ? 0 : drive.total_bytes - freeAfter;
  const usedPercent =
    drive === null || drive.total_bytes <= 0 ? 0 : (usedAfter / drive.total_bytes) * 100;
  const destinations: { dest: Destination; label: string }[] = [
    { dest: 'recycle', label: t('cleanup.review.legendRecycle') },
    { dest: 'tool', label: t('cleanup.review.legendTool') },
    { dest: 'permanent', label: t('cleanup.review.legendPermanent') },
  ];

  return (
    <div className="review">
      <header className="review-head">
        <div className="review-head-text">
          <h1 id="review-title" className="review-title" tabIndex={-1} ref={titleRef}>
            {t('cleanup.review.title')}
          </h1>
          <p className="review-crumbs">
            {drive !== null && (
              <>
                <UntrustedText value={driveDisplayName(drive)} />
                <span className="review-crumb-sep" aria-hidden="true">
                  {'/'}
                </span>
              </>
            )}
            {t('cleanup.review.crumb')}
          </p>
        </div>
        <button type="button" className="btn-ghost" onClick={onBack} disabled={working}>
          {t(backTo === 'summary' ? 'cleanup.review.backSummary' : 'cleanup.review.back')}
        </button>
      </header>
      {skipped.length > 0 && (
        // Arriba, donde se mira al entrar: una regla saltada nunca impide revisar el resto.
        <div className="review-skipped" role="status">
          {skipped.map((s) => {
            const candidate = candidates.get(s.candidate_id);
            const name = candidate === undefined ? s.rule_id : ruleName(candidate, lang, t);
            return (
              <p key={s.candidate_id} className="summary-strip" data-tone="warn">
                {t('cleanup.review.skipped', {
                  name: untrustedLabel(name),
                  tool: untrustedLabel(s.tool),
                })}
              </p>
            );
          })}
        </div>
      )}
      {stopped.length > 0 && (
        <p role="status" className="summary-strip" data-tone="warn">
          {stopped.length === 1
            ? t('cleanup.review.blockedOne', { size: bytes(stoppedBytes) })
            : t('cleanup.review.blockedMany', {
                count: number(stopped.length),
                size: bytes(stoppedBytes),
              })}
        </p>
      )}
      <div className="review-body">
        <div className="review-main">
          <ul className="review-list" aria-label={t('cleanup.review.list')}>
            {groups.map(renderGroup)}
          </ul>
          {guides.length > 0 && (
            <section className="review-guide" aria-labelledby="review-guide-title">
              <h2 id="review-guide-title" className="review-guide-title">
                {t('cleanup.review.guideTitle')}
              </h2>
              <p>{t('cleanup.review.guideIntro')}</p>
              {guides.map((c) => (
                <div key={c.id} className="review-guide-item">
                  <b>
                    <UntrustedText value={ruleName(c, lang, t)} />
                  </b>
                  <GuideCommand text={c.guide_text!} />
                </div>
              ))}
            </section>
          )}
        </div>
        <aside className="review-panel" aria-labelledby="review-panel-title">
          <div className="review-panel-inner">
            <h2 id="review-panel-title" className="review-panel-title">
              {t('cleanup.review.panel')}
            </h2>
            <p className="review-total num">{bytes(total)}</p>
            <p className="review-count">
              {cleanups === 1
                ? t('cleanup.review.inCleanupsOne')
                : t('cleanup.review.inCleanups', { count: number(cleanups) })}
            </p>
            <div className="review-split" aria-hidden="true">
              {destinations.map(({ dest }) =>
                totals[dest] > 0 ? (
                  <i
                    key={dest}
                    className="review-split-seg"
                    data-dest={dest}
                    style={{ inlineSize: `${percent(totals[dest])}%` }}
                  />
                ) : null,
              )}
            </div>
            <dl className="review-legend" aria-label={t('cleanup.review.split')}>
              {destinations.map(({ dest, label }) => (
                <div key={dest} className="review-legend-row">
                  <dt>
                    <i className="review-key" data-dest={dest} aria-hidden="true" />
                    {label}
                  </dt>
                  <dd className="num">{bytes(totals[dest])}</dd>
                </div>
              ))}
            </dl>
            {drive !== null && (
              <div className="review-after">
                <p>
                  {t('cleanup.review.after', {
                    drive: untrustedLabel(`${drive.letter}:`),
                    size: bytes(freeAfter),
                  })}
                </p>
                {totals.recycle > 0 && (
                  <p className="review-after-bin">
                    {t('cleanup.review.afterBin', { size: bytes(totals.recycle) })}
                  </p>
                )}
                <div className="review-usage" aria-hidden="true">
                  <i style={{ inlineSize: `${usedPercent}%` }} />
                </div>
                <p className="review-used num">
                  {t('cleanup.review.used', {
                    used: bytes(usedAfter),
                    total: bytes(drive.total_bytes),
                  })}
                </p>
              </div>
            )}
            <div className="review-actions">
              {busy && <p role="alert">{t('cleanup.preview.busy')}</p>}
              {pending.length > 0 && <p>{t('cleanup.preview.needApproval')}</p>}
              {runnable.length === 0 && <p>{t('cleanup.preview.nothingRunnable')}</p>}
              {message !== null && <p role="alert">{message}</p>}
              {shaders && (
                <p className="review-warn" role="note">
                  {t('cleanup.review.shaderWarning')}
                </p>
              )}
              <button
                type="button"
                className="btn-primary"
                disabled={!canConfirm}
                onClick={() => (permanentItems.length > 0 ? setStep('permanent') : void doRun())}
              >
                {working
                  ? t('cleanup.preview.working')
                  : permanentItems.length > 0
                    ? t('cleanup.preview.confirmPermanent')
                    : t('cleanup.review.clean', { size: bytes(total) })}
              </button>
              <button
                type="button"
                disabled={working || busy || runnable.length === 0}
                onClick={() => void run(() => api.dryRun(plan!.plan_id))}
              >
                {t('cleanup.review.simulate')}
              </button>
              <p className="review-note">{t('cleanup.review.note')}</p>
            </div>
          </div>
        </aside>
      </div>
      {listOf !== null &&
        (() => {
          const group = groups.find((g) => g.ruleId === listOf);
          if (group === undefined) return null;
          const name =
            group.candidate === undefined ? group.ruleId : ruleName(group.candidate, lang, t);
          return (
            <ModalDialog
              title={t('cleanup.review.listTitle', { name: untrustedLabel(name) })}
              onDismiss={() => setListOf(null)}
              actions={
                <button type="button" onClick={() => setListOf(null)}>
                  {t('cleanup.review.close')}
                </button>
              }
            >
              <ul className="review-targets">
                {group.items
                  .filter((item) => item.command === undefined)
                  .map((item) => (
                    <li key={item.id} className="review-target">
                      <span className="review-target-name review-row-path">
                        <UntrustedText value={item.path} />
                      </span>
                      <span className="review-target-size num">{bytes(item.size_on_disk)}</span>
                    </li>
                  ))}
              </ul>
            </ModalDialog>
          );
        })()}
      {step === 'permanent' && (
        <ModalDialog
          title={t('cleanup.permanent.titleSize', { size: bytes(totals.permanent) })}
          step={working ? t('cleanup.permanent.step2') : t('cleanup.permanent.step1')}
          onDismiss={working ? undefined : () => setStep('main')}
          actions={
            <>
              <button type="button" onClick={() => setStep('main')} disabled={working}>
                {t('cleanup.permanent.back')}
              </button>
              <button
                type="button"
                className="danger"
                onClick={() => void doRun()}
                disabled={working}
              >
                {working ? t('cleanup.preview.working') : t('cleanup.permanent.continue')}
              </button>
            </>
          }
        >
          <p>{t('cleanup.permanent.intro')}</p>
          <ul className="review-targets">
            {permanentItems.map((item) => {
              const candidate = candidates.get(item.candidate_id);
              const name = candidate === undefined ? item.rule_id : ruleName(candidate, lang, t);
              const files = candidate?.files ?? 0;
              return (
                <li key={item.id} className="review-target">
                  <b className="review-target-name">
                    <UntrustedText value={name} />
                  </b>
                  <span className="review-target-size num">{bytes(item.size_on_disk)}</span>
                  <small className="review-target-where">
                    {files > 0 && `${filesText(files)} · `}
                    <UntrustedText value={item.path} />
                  </small>
                </li>
              );
            })}
          </ul>
          <p>{t('cleanup.permanent.next')}</p>
          {message !== null && <p role="alert">{message}</p>}
        </ModalDialog>
      )}
    </div>
  );
}
