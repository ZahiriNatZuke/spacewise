import { useEffect, useRef, useState, type ReactNode } from 'react';

import { FocusNote } from '../../components/FocusNote';
import { useI18n, type MessageKey } from '../../i18n';
import type { CandidateDto, ManualReportDto, NodeId, NodeView } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { copyText, defaultSelection, isInRecycleBin } from '../cleanup/cleanup-model';
import { ruleName } from '../rule-name';
import { canEnter, type Entry } from './layout';
import { CATEGORY_LABEL, nameOf, shareOf } from './text';

/** Marcas por las que el backend no envía un nodo: nube o carpeta que no se leyó entera. */
const NOT_SENDABLE: readonly string[] = ['cloud_only', 'unreadable', 'not_entered', 'truncated'];

/**
 * Lo que el modo experto puede enviar a la Papelera: solo una pista, el backend vuelve a mirar.
 * Una ruta excluida en Ajustes nunca se envía (REQ-097).
 */
function sendable(node: NodeView, scanRoot: NodeId): boolean {
  return (
    node.id !== scanRoot &&
    node.tier !== 'system' &&
    node.contains_system !== true &&
    node.excluded !== true &&
    !(node.flags ?? []).some((flag) => NOT_SENDABLE.includes(flag))
  );
}

/** Tiempo que se ve el aviso de «Copiado» antes de borrarse. */
const COPY_NOTICE_MS = 4000;

/** Copia la ruta completa para pegarla en el Explorador o en una consola (0.7.1). */
function CopyPath({ path }: { path: string }) {
  const { t } = useI18n();
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  useEffect(() => {
    if (state === 'idle') return;
    const timer = window.setTimeout(() => setState('idle'), COPY_NOTICE_MS);
    return () => window.clearTimeout(timer);
  }, [state]);
  return (
    <>
      <button
        type="button"
        className="link-btn"
        onClick={() => {
          // Vuelve a «idle» antes de copiar: el mismo resultado dos veces se anuncia dos veces.
          setState('idle');
          void copyText(path).then((ok) => setState(ok ? 'copied' : 'failed'));
        }}
      >
        {t('explorer.copyPath')}
      </button>
      {/* La región vive siempre: los lectores de pantalla no anuncian una que aparece ya llena.
          Sin role=status para no competir con los avisos del panel. */}
      <span className="explorer-copy-note" aria-live="polite">
        {state === 'idle'
          ? ''
          : ` ${t(state === 'copied' ? 'cleanup.copied' : 'cleanup.copyFailed')}`}
      </span>
    </>
  );
}

export type Recycle =
  | { status: 'working'; nodeId: NodeId }
  | { status: 'done'; nodeId: NodeId; report: ManualReportDto }
  | { status: 'cancelled'; nodeId: NodeId }
  | { status: 'error'; nodeId: NodeId; reason: string };

interface Props {
  /** Lo seleccionado o, si no hay nada, la carpeta que se mira (REQ-014). */
  entry: Entry;
  path: string;
  /** Raíz del análisis: nunca se envía. */
  rootId: NodeId;
  /** Lo que el disco usa de más (o de menos, en negativo) respecto al mapa (REQ-021). */
  gap: number;
  /** Opens the explanation of that difference in the guide. */
  onLearnMore?: () => void;
  /** La pieza señalada en el mapa, para marcar su fila. */
  hover: string | null;
  onHover: (key: string | null) => void;
  onPick: (key: string) => void;
  onEnter: (key: string) => void;
  /** Abre la lista de lo que agrupa el bloque «elementos pequeños». */
  onList?: (key: string) => void;
  /** Limpiezas del análisis; `null` si desde aquí no se limpia. */
  candidates: readonly CandidateDto[] | null;
  queued: readonly number[];
  /** Lo marcado en Limpieza; `null` si vale la preselección. */
  picked: readonly number[] | null;
  /** Lo que ya se limpió de este análisis: no se ofrece otra vez. */
  cleaned: readonly number[];
  onAdd: (candidateId: number) => void;
  onGoToCleanup?: () => void;
  canOpen: boolean;
  onOpen: (nodeId: NodeId) => void;
  openError: boolean;
  expertMode: boolean;
  recycle: Recycle | null;
  sent: ReadonlySet<NodeId>;
  onSend: (nodeId: NodeId) => void;
}

/** Lo seleccionado en el mapa y lo que se puede hacer con ello. Nunca sigue al puntero. */
export function DetailPanel(props: Props) {
  const { entry, path, rootId, hover, candidates, queued, picked, cleaned, recycle } = props;
  const { t, bytes, number, lang } = useI18n();
  const d = entry.datum;
  const inView = entry.depth > 0;
  const nodeId = d.isOthers || d.protectedZone ? null : (d.node?.id ?? null);
  const match =
    nodeId === null || d.excluded
      ? undefined
      : candidates?.find((c) => c.node_id === nodeId && !c.protected);
  // Modo experto (REQ-091): el nodo en sí, también si es zona protegida de Datos del usuario.
  const expertNode = props.expertMode && !d.isOthers ? d.node : null;
  const canSend =
    expertNode !== null && sendable(expertNode, rootId) && !props.sent.has(expertNode.id);
  const recycleHere = recycle !== null && recycle.nodeId === expertNode?.id ? recycle : null;
  const panel = useRef<HTMLElement>(null);
  // Set by the buttons of this panel that vanish once used, so the focus is not left behind
  // (REQ-045): after sending, to what happened; after adding, to the way to the cleanup.
  const sending = useRef(false);
  const added = useRef(false);
  const settled = recycle !== null && recycle.status !== 'working';
  useEffect(() => {
    if (!sending.current || !settled) return;
    sending.current = false;
    panel.current?.querySelector<HTMLElement>('[data-focus="recycled"]')?.focus();
  }, [settled]);
  useEffect(() => {
    if (!added.current) return;
    added.current = false;
    panel.current?.querySelector<HTMLElement>('[data-focus="go-cleanup"]')?.focus();
  }, [queued, picked]);
  let expertNote: MessageKey | null = null;
  // Una ruta excluida ya lleva su propia nota (REQ-097).
  if (expertNode !== null && expertNode.excluded !== true) {
    if (expertNode.tier === 'system') expertNote = 'expert.systemLocked';
    else if (expertNode.contains_system === true) expertNote = 'expert.containsSystem';
    else if (expertNode.tier === 'user_data') expertNote = 'expert.userData';
  }

  let cleanup: ReactNode = null;
  if (match !== undefined && !cleaned.includes(match.id)) {
    const executable = match.actionability.kind === 'executable';
    const chosen =
      queued.includes(match.id) ||
      (picked === null ? defaultSelection([match]).has(match.id) : picked.includes(match.id));
    cleanup =
      executable && !chosen ? (
        <button
          type="button"
          onClick={() => {
            added.current = true;
            props.onAdd(match.id);
          }}
        >
          {t('explorer.addToCleanup')}
        </button>
      ) : (
        <p className="explorer-detail-note">
          {executable ? t('explorer.alreadyQueued') : t('explorer.guideOnly')}{' '}
          <button
            type="button"
            className="link-btn"
            data-focus="go-cleanup"
            onClick={props.onGoToCleanup}
          >
            {t('explorer.goToCleanup')}
          </button>
        </p>
      );
  }

  // La categoría propia no dice de qué está llena: una con regla conserva la suya.
  const inside = d.node?.inside ?? [];
  const kinds = inside.length;
  const main = kinds > 1 ? inside[0]! : d.category;
  const category = t(CATEGORY_LABEL[main]);
  const enterable = inView && canEnter(d);
  return (
    <aside ref={panel} className="explorer-detail" aria-label={t('explorer.details')}>
      <div className="explorer-detail-head">
        <h2 className="explorer-detail-name" tabIndex={-1}>
          {d.isOthers ? nameOf(d, t) : <UntrustedText value={d.name} />}
        </h2>
        <p className="explorer-detail-size">{bytes(d.bytes)}</p>
        {entry.parent !== null && (
          <p className="explorer-detail-note">
            {t('explorer.shareIn', {
              percent: number(shareOf(entry), 1),
              name: untrustedLabel(entry.parent.datum.name),
            })}
          </p>
        )}
        {d.isOthers ? (
          <p className="explorer-detail-note">
            {d.count > 0 && `${t('explorer.average', { size: bytes(d.bytes / d.count) })}. `}
            {t('explorer.othersNote')}{' '}
            {props.onList !== undefined && d.count > 0 && (
              <button
                type="button"
                className="link-btn"
                data-focus="list-small"
                onClick={() => props.onList?.(d.key)}
              >
                {t('explorer.listSmall', { count: d.count })}
              </button>
            )}
          </p>
        ) : (
          // En la raíz la ruta es el propio nombre.
          path !== d.name && (
            <p className="explorer-detail-note explorer-detail-path">
              <UntrustedText value={path} selectable /> <CopyPath key={path} path={path} />
            </p>
          )
        )}
        <p className="explorer-detail-note explorer-detail-cat">
          <span className="explorer-swatch" data-category={main} aria-hidden="true" />
          {kinds > 1
            ? t('explorer.mixed', { category, count: kinds })
            : match === undefined
              ? category
              : t('explorer.ruleSuffix', {
                  category,
                  rule: untrustedLabel(ruleName(match, lang, t)),
                })}
        </p>
        {kinds > 1 && match !== undefined && (
          <p className="explorer-detail-note">
            {t('explorer.rule', { rule: untrustedLabel(ruleName(match, lang, t)) })}
          </p>
        )}
        {props.gap !== 0 && (
          <p className="explorer-detail-note explorer-gap">
            {t(props.gap > 0 ? 'explorer.gapMissing' : 'explorer.gapExtra', {
              size: bytes(Math.abs(props.gap)),
            })}
            {props.onLearnMore !== undefined && (
              <>
                {' '}
                <button type="button" className="link-btn" onClick={props.onLearnMore}>
                  {t('summary.learnMore')}
                </button>
              </>
            )}
          </p>
        )}
        {d.protectedZone && expertNote === null && (
          <p className="explorer-detail-note">{t('explorer.protected')}</p>
        )}
        {d.excluded && <p className="explorer-detail-note">{t('explorer.excludedNote')}</p>}
        {expertNote !== null && <p className="explorer-detail-note">{t(expertNote)}</p>}
      </div>
      {(enterable || cleanup !== null || canSend || (props.canOpen && nodeId !== null)) && (
        <div className="explorer-detail-actions">
          {enterable && (
            <button type="button" data-tour="map-enter" onClick={() => props.onEnter(d.key)}>
              {t('explorer.enter')}
            </button>
          )}
          {cleanup}
          {canSend && expertNode !== null && (
            <button
              type="button"
              disabled={recycle?.status === 'working'}
              onClick={() => {
                sending.current = true;
                props.onSend(expertNode.id);
              }}
            >
              {recycleHere?.status === 'working' ? t('expert.recycling') : t('expert.recycle')}
            </button>
          )}
          {props.canOpen && nodeId !== null && (
            <button type="button" onClick={() => props.onOpen(nodeId)}>
              {t('explorer.openInExplorer')}
            </button>
          )}
        </div>
      )}
      {props.openError && (
        <p className="explorer-detail-note" role="alert">
          {t('explorer.openFailed')}
        </p>
      )}
      {recycleHere !== null && recycleHere.status !== 'working' && (
        <RecycleMessage recycle={recycleHere} />
      )}
      {d.kids.length > 0 && (
        <>
          <h3 className="explorer-detail-heading">{t('explorer.inside')}</h3>
          <ul className="explorer-detail-list" onPointerLeave={() => props.onHover(null)}>
            {d.kids.map((kid) => (
              <li key={kid.key}>
                <button
                  type="button"
                  data-on={kid.key === hover ? 'true' : undefined}
                  onPointerEnter={() => props.onHover(kid.key)}
                  onClick={() => props.onPick(kid.key)}
                >
                  <span
                    className="explorer-swatch"
                    data-category={kid.category}
                    data-small={kid.isOthers ? 'true' : undefined}
                    aria-hidden="true"
                  />
                  <span className="explorer-detail-child">
                    {kid.isOthers ? nameOf(kid, t) : <UntrustedText value={kid.name} />}
                  </span>
                  {kid.excluded && (
                    <span className="explorer-excluded-mark">{t('explorer.excluded')}</span>
                  )}
                  {kid.protectedZone && (
                    <svg
                      viewBox="0 0 14 14"
                      className="explorer-detail-lock"
                      role="img"
                      aria-label={t('explorer.protected')}
                    >
                      <rect x="2" y="6.5" width="10" height="7" />
                      <path d="M4.5 6.5V4.5a2.5 2.5 0 0 1 5 0v2" fill="none" />
                    </svg>
                  )}
                  <span className="num">{bytes(kid.bytes)}</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className="explorer-detail-hint">
        {t('explorer.hintMouse')} <kbd>{t('explorer.keyEnter')}</kbd> {t('explorer.hintEnter')}
        {' · '}
        <kbd>{t('explorer.keyBack')}</kbd> {t('explorer.hintUp')}
      </p>
    </aside>
  );
}

export function movedToBin(item: ManualReportDto['items'][number]): boolean {
  return isInRecycleBin(item.result);
}

/** Lo que pasó con «Enviar a la Papelera» (REQ-091). */
function RecycleMessage({ recycle }: { recycle: Exclude<Recycle, { status: 'working' }> }) {
  const { t, bytes, number } = useI18n();
  if (recycle.status === 'cancelled') {
    return (
      <FocusNote className="explorer-detail-note" data-focus="recycled">
        {t('expert.recycleCancelled')}
      </FocusNote>
    );
  }
  if (recycle.status === 'error') {
    return (
      <FocusNote className="explorer-detail-note" role="alert" data-focus="recycled">
        <UntrustedText value={t('expert.recycleError', { reason: recycle.reason })} />
      </FocusNote>
    );
  }
  const { report } = recycle;
  const done = report.items.filter(movedToBin).length;
  // Lo que se quedó dentro de una carpeta (excluido, protegido o en la nube) no cuenta como enviado.
  const failed = report.items.reduce((sum, item) => sum + item.failed_bytes, 0);
  const parts =
    done === 0
      ? [t('expert.notSent')]
      : report.moved_to_recycle_bin_bytes === 0 && report.kept_bytes > 0
        ? [t('expert.allKept', { size: bytes(report.kept_bytes) })]
        : [
            done < report.items.length
              ? t('expert.partial', { done: number(done), total: number(report.items.length) })
              : t('expert.recycled', { size: bytes(report.moved_to_recycle_bin_bytes) }),
            report.kept_bytes > 0 ? t('expert.kept', { size: bytes(report.kept_bytes) }) : null,
            failed > 0 ? t('expert.failedInside', { size: bytes(failed) }) : null,
          ];
  return (
    <FocusNote className="explorer-detail-note" data-focus="recycled">
      {parts.filter((part) => part !== null).join(' ')}
    </FocusNote>
  );
}
