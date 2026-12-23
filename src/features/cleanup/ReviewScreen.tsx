import { useEffect, useMemo, useRef, useState } from 'react';

import { useApp } from '../../app/state';
import { ModalDialog } from '../../components/ModalDialog';
import { useI18n, type MessageKey } from '../../i18n';
import type { CandidateDto, PreviewItemDto, PreviewSkippedDto } from '../../ipc/types';
import { driveDisplayName } from '../../lib/drive-label';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { ruleLoses, ruleName } from '../rule-name';
import {
  needsApproval,
  permanentOffered,
  reasonText,
  resultKind,
  SHADER_CACHE_RULES,
} from './cleanup-model';
import { FileListDialog } from './FileListDialog';
import { ByHand, CopyLine, Icon, useAmount, Working } from './parts';
import { UV_RULE } from './RunningScreen';
import type { CleanupPlan } from './session';

/** Why a chosen candidate is not in the plan, when it is not a missing tool. */
const LEFT_OUT: Record<Exclude<PreviewSkippedDto['reason'], 'tool_not_found'>, MessageKey> = {
  excluded_inside: 'cleanup.confirm.excludedInside',
  protected_inside: 'cleanup.confirm.protectedInside',
  missing: 'cleanup.confirm.gone',
};
/** Carpetas que se ven en cada fila; el resto, en la lista de archivos. */
const FOLDERS_SHOWN = 3;
/** Cada cuánto se mira si ya terminó la otra limpieza. */
const BUSY_MS = 2000;

interface PlanRow {
  ruleId: string;
  /** De mayor a menor. */
  items: readonly PreviewItemDto[];
  head: CandidateDto | undefined;
  bytes: number;
  files: number;
  /** Nombre de la herramienta que la limpia; `null` si la limpia Spacewise. */
  tool: string | null;
}

function groupRows(
  items: readonly PreviewItemDto[],
  byId: ReadonlyMap<number, CandidateDto>,
): PlanRow[] {
  const rows = new Map<string, PreviewItemDto[]>();
  for (const item of items) {
    const own = rows.get(item.rule_id);
    if (own === undefined) rows.set(item.rule_id, [item]);
    else own.push(item);
  }
  return [...rows]
    .map(([ruleId, own]) => {
      const sorted = [...own].sort((a, b) => b.size_on_disk - a.size_on_disk);
      return {
        ruleId,
        items: sorted,
        head: byId.get(sorted[0]!.candidate_id),
        bytes: own.reduce((sum, i) => sum + i.size_on_disk, 0),
        files: own.reduce((sum, i) => sum + (byId.get(i.candidate_id)?.files ?? 0), 0),
        tool: sorted.find((i) => i.command !== undefined)?.command?.tool ?? null,
      };
    })
    .sort((a, b) => b.bytes - a.bytes);
}

const sum = (rows: readonly PlanRow[]) => rows.reduce((total, row) => total + row.bytes, 0);

/**
 * Paso «Confirmar» (REQ-005 a REQ-008): la lista exacta, dos cifras que no se suman y un solo botón
 * que borra. Lo que no puede correr va aparte y no frena lo demás.
 */
export function ReviewScreen({ plan }: { plan: CleanupPlan }) {
  const { api, state, cleanup, setPicked } = useApp();
  const { t, lang, bytes, number } = useI18n();
  const amount = useAmount();
  const revision = state.recommendationsRevision;
  const byId = useMemo(() => new Map(plan.candidates.map((c) => [c.id, c])), [plan.candidates]);
  const rows = useMemo(() => groupRows(plan.preview?.items ?? [], byId), [plan.preview, byId]);
  const pending = useMemo(
    () =>
      groupRows(
        plan.left.filter((i) => needsApproval(i.command)),
        byId,
      ),
    [plan.left, byId],
  );
  const stopped = useMemo(
    () =>
      groupRows(
        plan.left.filter((i) => !needsApproval(i.command)),
        byId,
      ),
    [plan.left, byId],
  );
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [filesOf, setFilesOf] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [simulated, setSimulated] = useState<{ planId: string; texts: Record<string, string> }>({
    planId: '',
    texts: {},
  });
  // Otra limpieza en marcha (p. ej. una tarea programada): el botón espera y se activa solo.
  const [busy, setBusy] = useState(false);
  const turnedBusy = state.notice?.kind === 'busy';
  useEffect(() => {
    let alive = true;
    const ask = () =>
      api.getCleanupBusy().then(
        (value) => {
          if (alive) setBusy(value);
        },
        () => undefined,
      );
    void ask();
    const timer = setInterval(() => void ask(), BUSY_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, [api, turnedBusy]);

  const forever = new Set(plan.permanent);
  const isForever = (row: PlanRow) => row.items.some((i) => forever.has(i.candidate_id));
  const bin = rows.filter((row) => row.tool === null && !isForever(row));
  const gone = rows.filter(isForever);
  const tools = rows.filter((row) => row.tool !== null);
  const direct = [...gone, ...tools];
  const toolNames = [...new Set(tools.map((row) => row.tool!))].join(', ');
  const nameOf = (row: PlanRow) =>
    row.head === undefined ? row.ruleId : ruleName(row.head, lang, t);
  /** Otras limpiezas elegidas que van dentro de esta: se van con ella. */
  const insideOf = (row: PlanRow): string[] => {
    const own = new Set(row.items.map((i) => i.candidate_id));
    const inner = (plan.preview?.contained ?? [])
      .filter((c) => own.has(c.inside))
      .map((c) => byId.get(c.candidate_id))
      .filter((c) => c !== undefined && c.rule_id !== row.ruleId)
      .map((c) => ruleName(c!, lang, t));
    return [...new Set(inner)];
  };

  const prepare = (ids: readonly number[]) => cleanup.prepare({ ...plan, ids }, revision);

  const root = useRef<HTMLDivElement>(null);
  // Row to focus once the plan without the removed one arrives (REQ-045); '' is the title.
  const next = useRef<string | null>(null);
  useEffect(() => {
    const rule = next.current;
    if (rule === null) return;
    next.current = null;
    const found = [...root.current!.querySelectorAll<HTMLElement>('[data-remove]')].find(
      (button) => button.dataset['remove'] === rule,
    );
    (found ?? root.current!.querySelector<HTMLElement>('h1'))?.focus();
  }, [plan]);

  /** Quitar una fila la desmarca también en la lista: al volver sigue igual. */
  const remove = (row: { items: readonly { candidate_id: number }[]; ruleId: string }) => {
    const out = new Set(row.items.map((i) => i.candidate_id));
    // Lo que iba dentro de ella es otra limpieza: sigue elegido y pasa a contar por su cuenta.
    const ids = plan.ids.filter((id) => !out.has(id));
    // Se descuenta de lo marcado: ahí también está lo de administrador, que no va en este plan.
    setPicked([...(state.picked ?? plan.ids), ...state.queued].filter((id) => !out.has(id)));
    const order = [...root.current!.querySelectorAll<HTMLElement>('[data-remove]')].map(
      (button) => button.dataset['remove']!,
    );
    const at = order.indexOf(row.ruleId);
    next.current = order[at + 1] ?? order[at - 1] ?? '';
    if (ids.length === 0) cleanup.close();
    else prepare(ids);
  };

  const toggle = (id: string) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const simulate = async (row: PlanRow) => {
    const planId = plan.preview!.plan_id;
    let text: string;
    try {
      const report = await api.dryRun(planId);
      const own = report.items.filter((i) => i.rule_id === row.ruleId);
      const fine = own.filter((i) => resultKind(i.result) === 'dryRun');
      text =
        fine.length === own.length
          ? t('cleanup.confirm.simulated', { size: bytes(row.bytes) })
          : t('cleanup.confirm.simulatedPart', {
              count: number(fine.length),
              total: number(own.length),
            });
    } catch (e) {
      text = t('cleanup.confirm.simulateFailed', {
        error: untrustedLabel(e instanceof Error ? e.message : String(e)),
      });
    }
    setSimulated((prev) => ({
      planId,
      texts: { ...(prev.planId === planId ? prev.texts : {}), [row.ruleId]: text },
    }));
  };

  const detailsButton = (row: PlanRow) => (
    <button
      type="button"
      className="link-btn"
      data-tour="clean-details"
      aria-expanded={open.has(row.ruleId)}
      aria-controls={`confirm-tech-${row.ruleId}`}
      aria-label={t('cleanup.confirm.detailsOf', { name: untrustedLabel(nameOf(row)) })}
      onClick={() => toggle(row.ruleId)}
    >
      {t('cleanup.confirm.details')}
    </button>
  );

  const details = (row: PlanRow, runs: boolean) => {
    const offered = row.items
      .filter((i) => permanentOffered(i, byId.get(i.candidate_id)))
      .map((i) => i.candidate_id);
    const said =
      simulated.planId === plan.preview?.plan_id ? simulated.texts[row.ruleId] : undefined;
    return (
      <div
        className="confirm-tech"
        id={`confirm-tech-${row.ruleId}`}
        hidden={!open.has(row.ruleId)}
      >
        {row.items
          .filter((i) => i.command !== undefined)
          .map((i) => (
            <dl key={i.id}>
              <dt>{t('cleanup.confirm.command')}</dt>
              <dd>
                {runs ? (
                  // La lanza Spacewise al confirmar: nada que copiar (0.4.1).
                  <>
                    <code>
                      <UntrustedText value={i.command!.manual_line} />
                    </code>
                    <p className="confirm-runs">{t('cleanup.confirm.appRuns')}</p>
                  </>
                ) : i.command!.verification === 'untrusted' ||
                  i.command!.verification === 'blocked' ? (
                  // Spacewise la rechazó por seguridad: nunca se invita a ejecutarla a mano.
                  <p className="confirm-runs">{t('cleanup.confirm.refusedNoCopy')}</p>
                ) : (
                  <CopyLine text={i.command!.manual_line} />
                )}
              </dd>
              <dt>{t('cleanup.confirm.program')}</dt>
              <dd>
                <code>
                  <UntrustedText value={i.command!.exe} />
                </code>
              </dd>
              {i.command!.sha256 !== undefined && (
                <>
                  <dt>{t('cleanup.preview.sha')}</dt>
                  <dd>
                    <code>{i.command!.sha256}</code>
                  </dd>
                </>
              )}
              <dt>{t('cleanup.confirm.check')}</dt>
              <dd>
                {t(`cleanup.preview.verification.${i.command!.verification}`)}
                {i.command!.reason !== undefined && (
                  <>
                    {'. '}
                    <UntrustedText value={whyOf(i)} />
                  </>
                )}
              </dd>
            </dl>
          ))}
        {!runs && row.head?.guide_text !== undefined && (
          <dl>
            <dt>{t('cleanup.confirm.byHand')}</dt>
            <dd>
              <ByHand candidate={row.head} command={row.head.guide_text} />
            </dd>
          </dl>
        )}
        {row.tool === null && (
          <dl>
            <dt>{t('cleanup.confirm.how')}</dt>
            <dd>{t(isForever(row) ? 'cleanup.confirm.howForever' : 'cleanup.confirm.howBin')}</dd>
            <dt>{t('cleanup.confirm.folders')}</dt>
            <dd>
              <ul>
                {row.items.map((i) => (
                  <li key={i.id}>
                    <UntrustedText value={i.path} selectable />{' '}
                    <span className="num">{bytes(i.size_on_disk)}</span>
                  </li>
                ))}
              </ul>
            </dd>
          </dl>
        )}
        {runs && (
          <div className="confirm-options">
            <button
              type="button"
              className="link-btn"
              data-tour="clean-simulate"
              onClick={() => void simulate(row)}
            >
              {t('cleanup.confirm.simulate')}
            </button>
            {offered.length === row.items.length && (
              <label>
                <input
                  type="checkbox"
                  checked={isForever(row)}
                  onChange={(event) => cleanup.setPermanent(offered, event.target.checked)}
                />
                {t('cleanup.confirm.forever')}
              </label>
            )}
            {said !== undefined && <p role="status">{said}</p>}
          </div>
        )}
      </div>
    );
  };

  const whyOf = (item: PreviewItemDto): string => {
    const { reasons, reason } = item.command!;
    return reasons !== undefined && reasons.length > 0
      ? reasons.map((r) => reasonText(t, r)).join('; ')
      : (reason ?? '');
  };

  const warnings = (row: PlanRow): string[] => {
    const out: string[] = [];
    if (row.head !== undefined && !row.head.regenerates) out.push(t('cleanup.confirm.notBack'));
    if (SHADER_CACHE_RULES.has(row.ruleId)) out.push(t('cleanup.confirm.shaders'));
    return out;
  };

  const planRow = (row: PlanRow) => {
    const name = nameOf(row);
    const loses = row.head === undefined ? null : ruleLoses(row.head, lang, t);
    const shown = row.items.slice(0, FOLDERS_SHOWN);
    const rest = row.items.length - shown.length;
    return (
      <li key={row.ruleId} className="confirm-row" data-rule={row.ruleId}>
        <h2>
          <UntrustedText value={name} />
        </h2>
        <span className="num confirm-size">{amount(row.bytes, row.tool !== null)}</span>
        <p className="confirm-what">
          {loses !== null && (
            <span>
              <UntrustedText value={loses} />
            </span>
          )}
          <span className="confirm-folders">
            {row.files > 0 && `${t('cleanup.confirm.filesIn', { count: row.files })} `}
            {shown.map((item, index) => (
              <span key={item.id}>
                {index > 0 && ', '}
                <UntrustedText value={item.path} selectable />
              </span>
            ))}
            {rest > 0 && ` ${t('cleanup.confirm.andMore', { count: number(rest) })}`}
          </span>
        </p>
        <span className="confirm-dest">
          {row.tool !== null
            ? t('cleanup.confirm.byTool', { tool: untrustedLabel(row.tool) })
            : t(isForever(row) ? 'cleanup.confirm.toForever' : 'cleanup.confirm.toBin')}
        </span>
        {warnings(row).map((text) => (
          <p key={text} className="clean-note confirm-warn" data-tone="warn">
            <Icon name="warn" />
            {text}
          </p>
        ))}
        {insideOf(row).length > 0 && (
          <p className="confirm-what">
            {t('cleanup.confirm.includes', { names: untrustedLabel(insideOf(row).join(', ')) })}
          </p>
        )}
        {row.tool !== null && (
          <p className="confirm-what">
            {t('cleanup.confirm.toolDecides', { tool: untrustedLabel(row.tool) })}
            {row.items.some((i) => i.rule_id === UV_RULE) && ` ${t('cleanup.run.uvSlow')}`}
          </p>
        )}
        <span className="confirm-acts">
          {row.tool === null && (
            <button
              type="button"
              className="link-btn"
              aria-haspopup="dialog"
              aria-label={t('cleanup.confirm.filesOf', { name: untrustedLabel(name) })}
              onClick={() => setFilesOf(row.ruleId)}
            >
              {t('cleanup.confirm.files')}
            </button>
          )}
          {detailsButton(row)}
          <button
            type="button"
            className="link-btn"
            data-remove={row.ruleId}
            aria-label={t('cleanup.confirm.removeOf', { name: untrustedLabel(name) })}
            onClick={() => remove(row)}
          >
            {t('cleanup.confirm.remove')}
          </button>
        </span>
        {details(row, true)}
      </li>
    );
  };

  const foreverBytes = sum(gone);
  // 0.4.1: la Papelera de cada disco tiene un tope. Lo que lo pasa, Windows lo borra para siempre
  // sin avisar (lo más antiguo, también lo recién mandado): se dice antes de confirmar.
  const binOf = state.bins[plan.drive.letter];
  const binBytes = sum(bin);
  const capacity = binOf?.capacity;
  const overflow =
    capacity === undefined || bin.length === 0
      ? null
      : binBytes > capacity
        ? ({ kind: 'tooBig', capacity } as const)
        : binBytes + (binOf?.bytes ?? 0) > capacity
          ? ({ kind: 'purge', capacity, lost: binBytes + (binOf?.bytes ?? 0) - capacity } as const)
          : null;
  const binForeverIds = bin.flatMap((row) =>
    row.items.every((i) => permanentOffered(i, byId.get(i.candidate_id)))
      ? row.items.map((i) => i.candidate_id)
      : [],
  );
  // Texto y botón según lo que va a pasar de verdad.
  let hint: string;
  let label: string;
  let act: () => void;
  if (rows.length === 0) {
    const first = pending[0];
    if (first === undefined) {
      hint = t('cleanup.confirm.nothing');
      label = t('cleanup.confirm.back');
      act = cleanup.close;
    } else {
      const tool = untrustedLabel(first.tool ?? '');
      hint = t('cleanup.confirm.onlyPending', { tool });
      label = t('cleanup.confirm.allow', { tool });
      act = () => cleanup.approve(plan, first.items[0]!.candidate_id, revision);
    }
  } else {
    act = () => cleanup.start(plan);
    if (gone.length > 0) {
      hint = t('cleanup.confirm.hintForever', { size: bytes(foreverBytes) });
      label = t('cleanup.confirm.goForever');
      act = () => setAsking(true);
    } else if (tools.length === 0) {
      hint = t('cleanup.confirm.hintBin');
      label = t('cleanup.confirm.goBin', { size: bytes(sum(bin)) });
    } else if (bin.length === 0) {
      hint = t('cleanup.confirm.hintTool');
      label = t('cleanup.confirm.goTool', { tool: untrustedLabel(toolNames) });
    } else {
      hint = t('cleanup.confirm.hintBoth', { tool: untrustedLabel(toolNames) });
      label = t('cleanup.confirm.goChosen', { count: rows.length });
    }
  }
  const waiting = busy && rows.length > 0;
  const listed = filesOf === null ? undefined : rows.find((row) => row.ruleId === filesOf);
  const notice = state.notice;

  return (
    <div className="clean confirm" ref={root}>
      <header className="clean-head">
        <div>
          <h1 tabIndex={-1}>{t('cleanup.confirm.title')}</h1>
          <p className="clean-meta">{t('cleanup.confirm.subtitle')}</p>
        </div>
      </header>
      <div className="clean-body">
        {rows.length > 0 && (
          <>
            {/* 0.4.1: primero lo que se libera al confirmar; lo de la Papelera aparte, porque
                sigue ocupando hasta vaciarla. */}
            <dl className="confirm-figures">
              <div>
                <dt>{t('cleanup.confirm.freeFigure')}</dt>
                <dd>
                  {direct.length === 0
                    ? t('cleanup.confirm.freeSame')
                    : amount(sum(direct), tools.length > 0)}
                </dd>
              </div>
              {bin.length > 0 && (
                <div>
                  <dt>{t('cleanup.confirm.binFigure')}</dt>
                  <dd>{bytes(sum(bin))}</dd>
                </div>
              )}
            </dl>
            {overflow !== null && (
              <div className="clean-note" data-tone="warn" role="alert">
                <p>
                  {overflow.kind === 'tooBig'
                    ? t('cleanup.confirm.binTooBig', {
                        drive: untrustedLabel(driveDisplayName(plan.drive)),
                        capacity: bytes(overflow.capacity),
                        size: bytes(binBytes),
                      })
                    : t('cleanup.confirm.binPurge', {
                        drive: untrustedLabel(driveDisplayName(plan.drive)),
                        capacity: bytes(overflow.capacity),
                        size: bytes(overflow.lost),
                      })}
                </p>
                {overflow.kind === 'tooBig' && (
                  <p>
                    {t(
                      binForeverIds.length > 0
                        ? 'cleanup.confirm.binTooBigFix'
                        : 'cleanup.confirm.binTooBigLess',
                    )}
                  </p>
                )}
                {overflow.kind === 'tooBig' && binForeverIds.length > 0 && (
                  <button type="button" onClick={() => cleanup.setPermanent(binForeverIds, true)}>
                    {t('cleanup.confirm.binInstead')}
                  </button>
                )}
              </div>
            )}
            <ul className="confirm-rows" aria-label={t('cleanup.confirm.list')}>
              {rows.map(planRow)}
            </ul>
          </>
        )}
        {notice?.kind === 'approved' && (
          <p role="status" className="clean-note" data-tone="ok">
            <Icon name="ok" />
            {t('cleanup.notice.approved')}
          </p>
        )}
        {notice?.kind === 'notApproved' && (
          <p role="status" className="clean-note">
            {t('cleanup.notice.notApproved')}
          </p>
        )}
        {pending.length > 0 && (
          <section className="confirm-aside" aria-labelledby="confirm-pending">
            <h2 id="confirm-pending">
              {t('cleanup.confirm.pending', { count: number(pending.length) })}
            </h2>
            {pending.map((row) => {
              const tool = untrustedLabel(row.tool ?? '');
              return (
                <div key={row.ruleId} className="confirm-box" data-rule={row.ruleId}>
                  <b>
                    <UntrustedText value={nameOf(row)} />
                    {' · '}
                    <span className="num">{amount(row.bytes, true)}</span>
                  </b>
                  <p>{t('cleanup.confirm.pendingText', { tool })}</p>
                  <div className="confirm-box-acts">
                    <button
                      type="button"
                      aria-disabled={state.preparing || undefined}
                      onClick={() => {
                        if (!state.preparing) {
                          cleanup.approve(plan, row.items[0]!.candidate_id, revision);
                        }
                      }}
                    >
                      {t('cleanup.confirm.allow', { tool })}
                    </button>
                    <button
                      type="button"
                      className="link-btn"
                      data-remove={row.ruleId}
                      onClick={() => remove(row)}
                    >
                      {t('cleanup.confirm.leaveOut')}
                    </button>
                    {detailsButton(row)}
                  </div>
                  {details(row, false)}
                </div>
              );
            })}
          </section>
        )}
        {stopped.length + plan.skipped.length > 0 && (
          <section className="confirm-aside" aria-labelledby="confirm-stopped">
            <h2 id="confirm-stopped">
              {t('cleanup.confirm.stopped', {
                count: number(stopped.length + plan.skipped.length),
              })}
            </h2>
            {stopped.map((row) => {
              const command = row.items[0]!.command!;
              return (
                <div key={row.ruleId} className="confirm-box" data-rule={row.ruleId}>
                  <b>
                    <UntrustedText value={nameOf(row)} />
                  </b>
                  <p>
                    {t(
                      command.verification === 'blocked'
                        ? 'cleanup.confirm.blocked'
                        : 'cleanup.confirm.untrusted',
                      { tool: untrustedLabel(command.tool) },
                    )}
                  </p>
                  {whyOf(row.items[0]!) !== '' && (
                    <p>
                      <UntrustedText value={whyOf(row.items[0]!)} />
                    </p>
                  )}
                  <div className="confirm-box-acts">{detailsButton(row)}</div>
                  {details(row, false)}
                </div>
              );
            })}
            {plan.skipped.map((skip) => {
              const candidate = byId.get(skip.candidate_id);
              return (
                <div key={skip.candidate_id} className="confirm-box" data-rule={skip.rule_id}>
                  <b>
                    <UntrustedText
                      value={candidate === undefined ? skip.rule_id : ruleName(candidate, lang, t)}
                    />
                  </b>
                  {skip.reason === 'tool_not_found' ? (
                    <p>{t('cleanup.confirm.notInstalled', { tool: untrustedLabel(skip.tool) })}</p>
                  ) : (
                    <>
                      <p>{t(LEFT_OUT[skip.reason])}</p>
                      {candidate !== undefined && (
                        <p>
                          <UntrustedText value={candidate.path} selectable />
                        </p>
                      )}
                    </>
                  )}
                  {/* Only a missing tool is offered by hand: the others would delete what stays. */}
                  {skip.reason === 'tool_not_found' && candidate?.guide_text !== undefined && (
                    <details>
                      <summary>{t('cleanup.confirm.details')}</summary>
                      <ByHand candidate={candidate} command={candidate.guide_text} />
                    </details>
                  )}
                </div>
              );
            })}
          </section>
        )}
      </div>
      <footer className="clean-foot">
        <div className="clean-foot-text">
          {(notice?.kind === 'cancelled' || notice?.kind === 'failed') && (
            <p role="alert" className="clean-note" data-tone="warn">
              {notice.kind === 'cancelled'
                ? t('cleanup.notice.cancelled')
                : t('cleanup.notice.failed', { error: untrustedLabel(notice.message) })}
            </p>
          )}
          {state.preparing && <Working text={t('cleanup.preparing')} />}
          <p role="status">
            {waiting ? t('cleanup.confirm.busy') : hint}
            {pending.length > 0 &&
              rows.length > 0 &&
              ` ${t('cleanup.confirm.pendingOut', { count: pending.length })}`}
          </p>
        </div>
        <div className="clean-foot-acts">
          {!(rows.length === 0 && pending.length === 0) && (
            <button type="button" className="clean-go" onClick={cleanup.close}>
              {t('cleanup.confirm.back')}
            </button>
          )}
          <button
            type="button"
            className="btn-primary"
            data-tour="clean-go"
            aria-busy={waiting || state.preparing || undefined}
            onClick={() => {
              if (!waiting && !state.preparing) act();
            }}
          >
            {waiting ? t('cleanup.confirm.waiting') : label}
          </button>
        </div>
      </footer>
      {listed !== undefined && (
        <FileListDialog
          api={api}
          planId={plan.preview!.plan_id}
          name={nameOf(listed)}
          items={listed.items}
          onClose={() => setFilesOf(null)}
        />
      )}
      {asking && gone.length > 0 && (
        <ModalDialog
          title={t('cleanup.permanent.titleSize', { size: bytes(foreverBytes) })}
          step={t('cleanup.permanent.step1')}
          onDismiss={() => setAsking(false)}
          actions={
            <>
              <button type="button" onClick={() => setAsking(false)}>
                {t('cleanup.cancel')}
              </button>
              <button
                type="button"
                className="btn-danger"
                onClick={() => {
                  setAsking(false);
                  cleanup.start(plan);
                }}
              >
                {t('cleanup.permanent.continue')}
              </button>
            </>
          }
        >
          <p>{t('cleanup.permanent.intro')}</p>
          <ul className="clean-paths">
            {gone.flatMap((row) =>
              row.items.map((item) => (
                <li key={item.id}>
                  <UntrustedText value={`${nameOf(row)}: ${item.path}`} selectable />
                  <span className="num">{bytes(item.size_on_disk)}</span>
                </li>
              )),
            )}
          </ul>
          <p>{t('cleanup.permanent.next')}</p>
        </ModalDialog>
      )}
    </div>
  );
}
