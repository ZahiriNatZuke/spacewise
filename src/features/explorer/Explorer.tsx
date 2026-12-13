import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { KeyboardEvent, ReactNode } from 'react';
import type { HierarchyNode } from 'd3-hierarchy';

import { useI18n, type MessageKey } from '../../i18n';
import {
  IpcError,
  type CandidateDto,
  type Category,
  type IpcApi,
  type ManualReportDto,
  type NodeId,
  type NodeView,
} from '../../ipc/types';
import { defaultSelection, isInRecycleBin } from '../cleanup/cleanup-model';
import { ruleName } from '../rule-name';
import { Segmented } from '../../components/Segmented';
import { StateMessage } from '../../components/StateMessage';
import { UntrustedText } from '../../lib/UntrustedText';
import { useColorPatterns } from '../../lib/color-patterns';
import { untrustedLabel } from '../../lib/untrusted-text';
import {
  SUNBURST_SIZE,
  TREEMAP_HEIGHT,
  TREEMAP_WIDTH,
  TREEMAP_DEPTH,
  VISIBLE_DEPTH,
  buildDatum,
  canEnter,
  sunburstLayout,
  treemapLayout,
  type Datum,
  type SizeMode,
  type Tile,
} from './layout';
import './explorer.css';

type Mode = 'sunburst' | 'treemap';

/** Tiempo que el panel conserva el bloque señalado al salir el puntero hacia él. */
const HOVER_GRACE_MS = 250;

export interface ExplorerProps {
  api: IpcApi;
  scanId: number;
  /** Nodo desde el que se explora (la raíz del disco). */
  rootId: NodeId;
  sizeMode?: SizeMode;
  /** Candidatos ya añadidos a la limpieza desde aquí (por id de candidato). */
  queued?: readonly number[];
  /** Sin esta función el panel no ofrece nada de limpieza ni consulta candidatos. */
  onAddToCleanup?: (candidateId: number) => void;
  onGoToCleanup?: () => void;
  /** Ofrecer «Mostrar en el Explorador» (el backend comprueba que la ruta aún existe). */
  canOpen?: boolean;
  /**
   * Modo experto encendido sobre el análisis vivo (REQ-091): ofrece «Enviar a la Papelera» en lo
   * que no es del nivel Sistema ni lo contiene. Nunca con un mapa guardado.
   */
  expertMode?: boolean;
  /** «Buscar duplicados» sobre el análisis vivo (REQ-095); sin ella no se ofrece. */
  onFindDuplicates?: () => void;
  /** Algo se fue a la Papelera desde aquí. */
  onMoved?: () => void;
}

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

type Recycle =
  | { status: 'working'; nodeId: NodeId }
  | { status: 'done'; nodeId: NodeId; report: ManualReportDto }
  | { status: 'cancelled'; nodeId: NodeId }
  | { status: 'error'; nodeId: NodeId; reason: string };

const CATEGORY_LABEL: Record<Category, MessageKey> = {
  games: 'explorer.category.games',
  apps: 'explorer.category.apps',
  system: 'explorer.category.system',
  dev: 'explorer.category.dev',
  other: 'explorer.category.other',
  cache: 'explorer.category.cache',
  personal: 'explorer.category.personal',
  cloud: 'explorer.category.cloud',
  unaccounted: 'explorer.category.unaccounted',
  free: 'explorer.category.free',
};

/** Separador de rutas de Windows. */
const SEP = String.fromCharCode(92);
/** Margen bajo el mapa y el panel, hasta el borde de la ventana. */
const BOTTOM_GAP = 24;
const MIN_MAIN_HEIGHT = 360;

/** Une nombres en una ruta de Windows; la raíz de un disco ya termina en barra. */
function joinPath(parts: readonly string[]): string {
  let out = '';
  for (const part of parts) {
    if (out !== '' && !out.endsWith(SEP)) out += SEP;
    out += part;
  }
  return out;
}

/** Recorta un rótulo a lo que cabe en `width` px (a ojo, letra de ~6,6 px). */
function fit(label: string, width: number): string {
  const max = Math.floor(width / 6.6);
  if (max <= 1) return '';
  return label.length <= max ? label : `${label.slice(0, max - 1)}…`;
}
const MIN_LOCK = 18;
/** Zonas protegidas (REQ-018): el contrato siempre trae `protected`. */
const IS_PROTECTED = (node: NodeView) => node.protected;

type Loaded = { status: 'loading' } | { status: 'error' } | { status: 'ready'; view: NodeView };

/** Respuesta guardada junto a la petición que la produjo, para no mostrar la de otro nodo. */
interface Held {
  scanId: number;
  nodeId: NodeId;
  result: Exclude<Loaded, { status: 'loading' }>;
}

interface Crumb {
  id: NodeId;
  name: string | null;
}

/** Candado de zona protegida; su `title` explica qué protege al pasar el ratón. */
function Lock({ x, y, title }: { x: number; y: number; title: string }) {
  return (
    <g className="explorer-lock" transform={`translate(${x - 7} ${y - 7})`} aria-hidden="true">
      <title>{title}</title>
      <rect x="2" y="6.5" width="10" height="7" />
      <path d="M4.5 6.5V4.5a2.5 2.5 0 0 1 5 0v2" fill="none" />
    </g>
  );
}

interface TileLabel {
  kind: 'head' | 'sub';
  x: number;
  y: number;
  name: string;
  size: string | null;
}

/**
 * Rótulo de un bloque del mosaico (maqueta explorar.html): los de primer nivel llevan arriba nombre
 * y tamaño; los de dentro, el nombre abajo a la izquierda. Los pequeños pierden el tamaño y los
 * diminutos, el rótulo.
 */
function tileLabel(tile: Tile, name: string, size: string): TileLabel | null {
  const { depth } = tile.item;
  const { x, y, width, height } = tile;
  if (width < 46 || height < 26) return null;
  if (depth === 1) {
    const withSize = width >= 90 && height >= 44;
    const room = width - 16 - (withSize ? size.length * 6.6 + 8 : 0);
    return {
      kind: 'head',
      x: x + 8,
      y: y + 17,
      name: fit(name, room),
      size: withSize ? size : null,
    };
  }
  if (width <= 70 || height <= 34) return null;
  return { kind: 'sub', x: x + 6, y: y + height - 6, name: fit(name, width - 12), size: null };
}

function percentOf(part: number, whole: number): number {
  return whole > 0 ? (part / whole) * 100 : 0;
}

/** Al cambiar de escaneo o de raíz se rehace el estado interno (miga, nodo cargado) con `key`. */
/** Patrón por categoría (modo daltonismo): ángulo y separación distintos, o puntos. */
const CATEGORY_PATTERN: Partial<
  Record<Category, { size: number; rotate: number; kind: 'line' | 'cross' | 'dot' }>
> = {
  games: { size: 6, rotate: 45, kind: 'line' },
  apps: { size: 6, rotate: 135, kind: 'line' },
  system: { size: 6, rotate: 90, kind: 'line' },
  dev: { size: 6, rotate: 0, kind: 'line' },
  cache: { size: 8, rotate: 45, kind: 'cross' },
  personal: { size: 12, rotate: 45, kind: 'line' },
  other: { size: 6, rotate: 0, kind: 'dot' },
  cloud: { size: 12, rotate: 0, kind: 'dot' },
};

export function Explorer(props: ExplorerProps) {
  return <ExplorerView key={`${props.scanId}:${props.rootId}`} {...props} />;
}

function ExplorerView({
  api,
  scanId,
  rootId,
  sizeMode = 'disk',
  queued = [],
  onAddToCleanup,
  onGoToCleanup,
  canOpen = true,
  expertMode = false,
  onFindDuplicates,
  onMoved,
}: ExplorerProps) {
  const { t, bytes, number, lang } = useI18n();
  const patternId = useId();
  const [colorPatterns] = useColorPatterns();
  const [mode, setMode] = useState<Mode>('treemap');
  const [trail, setTrail] = useState<Crumb[]>([{ id: rootId, name: null }]);
  const [held, setHeld] = useState<Held | null>(null);
  const [rootName, setRootName] = useState<string | null>(null);
  const [candidates, setCandidates] = useState<readonly CandidateDto[]>([]);
  const [focusKey, setFocusKey] = useState<string | null>(null);
  const [hoverKey, setHoverKey] = useState<string | null>(null);
  const hoverTimer = useRef<number | null>(null);
  const cancelHoverClear = () => {
    if (hoverTimer.current !== null) window.clearTimeout(hoverTimer.current);
    hoverTimer.current = null;
  };
  useEffect(() => () => cancelHoverClear(), []);
  const frame = useRef<HTMLDivElement>(null);
  const main = useRef<HTMLDivElement>(null);
  const [stage, setStage] = useState({ width: TREEMAP_WIDTH, height: TREEMAP_HEIGHT });
  const [openError, setOpenError] = useState(false);
  const [recycle, setRecycle] = useState<Recycle | null>(null);
  /** Nodos ya enviados a la Papelera en esta vista: no se ofrecen otra vez. */
  const [sent, setSent] = useState<ReadonlySet<NodeId>>(() => new Set());
  const pendingFocus = useRef<string | 'first' | null>(null);
  const currentId = trail[trail.length - 1]?.id ?? rootId;

  useEffect(() => {
    let cancelled = false;
    api.getNode(scanId, currentId, VISIBLE_DEPTH).then(
      (result) => {
        if (cancelled) return;
        if (currentId === rootId) setRootName(result.root.name);
        setHeld({ scanId, nodeId: currentId, result: { status: 'ready', view: result.root } });
      },
      () => {
        if (!cancelled) setHeld({ scanId, nodeId: currentId, result: { status: 'error' } });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [api, scanId, currentId, rootId]);

  const loaded = useMemo<Loaded>(
    () =>
      held !== null && held.scanId === scanId && held.nodeId === currentId
        ? held.result
        : { status: 'loading' },
    [held, scanId, currentId],
  );

  const datum = useMemo(
    () =>
      loaded.status === 'ready'
        ? buildDatum(
            loaded.view,
            sizeMode,
            IS_PROTECTED,
            mode === 'treemap' ? TREEMAP_DEPTH : VISIBLE_DEPTH,
          )
        : null,
    [loaded, sizeMode, mode],
  );
  // El mapa y el panel llenan el alto que queda hasta el borde de la ventana (maqueta: 20 px).
  const ready = datum !== null;
  useLayoutEffect(() => {
    const mainEl = main.current;
    const frameEl = frame.current;
    if (!ready || mainEl === null || frameEl === null) return;
    const measure = () => {
      const top = mainEl.getBoundingClientRect().top;
      const height = Math.max(MIN_MAIN_HEIGHT, Math.floor(window.innerHeight - top - BOTTOM_GAP));
      mainEl.style.height = `${height}px`;
      const { clientWidth: width, clientHeight: tall } = frameEl;
      if (width > 0 && tall > 0) {
        setStage((prev) =>
          prev.width === width && prev.height === tall ? prev : { width, height: tall },
        );
      }
    };
    measure();
    window.addEventListener('resize', measure);
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
    observer?.observe(frameEl);
    return () => {
      window.removeEventListener('resize', measure);
      observer?.disconnect();
    };
  }, [ready]);
  const sunburst = useMemo(
    () =>
      datum !== null && mode === 'sunburst'
        ? sunburstLayout(datum, Math.min(stage.width, stage.height) / SUNBURST_SIZE)
        : null,
    [datum, mode, stage],
  );
  const tiles = useMemo(
    () =>
      datum !== null && mode === 'treemap' ? treemapLayout(datum, stage.width, stage.height) : null,
    [datum, mode, stage],
  );
  const tree: HierarchyNode<Datum> | null = sunburst?.root ?? tiles?.root ?? null;

  const byKey = useMemo(() => {
    const map = new Map<string, HierarchyNode<Datum>>();
    tree?.descendants().forEach((item) => map.set(item.data.key, item));
    return map;
  }, [tree]);

  const firstKey = tree?.children?.[0]?.data.key ?? null;
  const tabStop = focusKey !== null && byKey.has(focusKey) ? focusKey : firstKey;

  // Tras cargar (entrar o subir) se devuelve el foco al bloque pedido.
  useEffect(() => {
    const wanted = pendingFocus.current;
    if (wanted === null || tree === null) return;
    const key = wanted === 'first' || !byKey.has(wanted) ? firstKey : wanted;
    pendingFocus.current = null;
    if (key === null) return;
    setFocusKey(key);
    frame.current?.querySelector<SVGElement>(`[data-key="${key}"]`)?.focus();
  }, [tree, byKey, firstKey]);

  const goTo = useCallback((depth: number, focus: string | null) => {
    pendingFocus.current = focus;
    setHoverKey(null);
    setTrail((current) => current.slice(0, depth + 1));
  }, []);

  const enter = useCallback((item: HierarchyNode<Datum>) => {
    const node = item.data.node;
    if (!canEnter(item.data) || node === null) return;
    pendingFocus.current = 'first';
    setHoverKey(null);
    setTrail((current) => [...current, { id: node.id, name: node.name }]);
  }, []);

  const up = useCallback(() => {
    if (trail.length < 2) return;
    goTo(trail.length - 2, `n${currentId}`);
  }, [trail.length, currentId, goTo]);

  const focusItem = (item: HierarchyNode<Datum> | undefined) => {
    if (item === undefined) return;
    setFocusKey(item.data.key);
    frame.current?.querySelector<SVGElement>(`[data-key="${item.data.key}"]`)?.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key === 'Backspace' || event.key === 'Escape') {
      if (trail.length < 2) return;
      event.preventDefault();
      up();
      return;
    }
    const key = (event.target as Element).getAttribute?.('data-key');
    const item = key === null || key === undefined ? undefined : byKey.get(key);
    if (item === undefined) return;
    const siblings = item.parent?.children ?? [];
    const at = siblings.indexOf(item);
    switch (event.key) {
      case 'Enter':
      case ' ':
        event.preventDefault();
        enter(item);
        break;
      case 'ArrowRight':
      case 'ArrowDown':
        if (event.key === 'ArrowDown' && item.children !== undefined) focusItem(item.children[0]);
        else focusItem(siblings[(at + 1) % siblings.length]);
        event.preventDefault();
        break;
      case 'ArrowLeft':
      case 'ArrowUp':
        if (event.key === 'ArrowUp' && item.depth > 1) focusItem(item.parent ?? undefined);
        else focusItem(siblings[(at + siblings.length - 1) % siblings.length]);
        event.preventDefault();
        break;
      case 'Home':
        focusItem(siblings[0]);
        event.preventDefault();
        break;
      case 'End':
        focusItem(siblings[siblings.length - 1]);
        event.preventDefault();
        break;
    }
  };

  const labelOf = (d: Datum) =>
    d.isOthers ? t('explorer.others', { count: number(d.count) }) : untrustedLabel(d.name);

  const parentBytes = (item: HierarchyNode<Datum>) => item.parent?.data.bytes ?? item.data.bytes;

  const ariaLabel = (item: HierarchyNode<Datum>) => {
    const d = item.data;
    const base = t('explorer.blockLabel', {
      name: labelOf(d),
      size: bytes(d.bytes),
      percent: number(percentOf(d.bytes, parentBytes(item))),
      category: t(CATEGORY_LABEL[d.category]),
    });
    const marked = d.protectedZone ? `${base}. ${t('explorer.protected')}` : base;
    return d.excluded ? `${marked}. ${t('explorer.excluded')}` : marked;
  };

  const blockProps = (item: HierarchyNode<Datum>) => {
    const d = item.data;
    const enterable = canEnter(d);
    return {
      'data-key': d.key,
      'data-category': d.category,
      'data-others': d.isOthers ? 'true' : undefined,
      'data-protected': d.protectedZone ? 'true' : undefined,
      'data-excluded': d.excluded ? 'true' : undefined,
      'data-active': (hoverKey ?? focusKey) === d.key ? 'true' : undefined,
      role: 'button',
      tabIndex: d.key === tabStop ? 0 : -1,
      'aria-label': ariaLabel(item),
      'aria-disabled': enterable ? undefined : true,
      onClick: () => enter(item),
      onFocus: () => setFocusKey(d.key),
      onMouseEnter: () => {
        cancelHoverClear();
        setHoverKey(d.key);
      },
      onMouseLeave: () => {
        // Un instante de gracia: el puntero puede ir al panel de detalle (y a su botón).
        cancelHoverClear();
        hoverTimer.current = window.setTimeout(
          () => setHoverKey((k) => (k === d.key ? null : k)),
          HOVER_GRACE_MS,
        );
      },
      className: 'explorer-block',
    };
  };

  // Candidatos del mismo escaneo, para relacionarlos con el nodo por su id (`node_id`).
  const withCleanup = onAddToCleanup !== undefined;
  useEffect(() => {
    if (!withCleanup) return;
    let alive = true;
    void (async () => {
      const all: CandidateDto[] = [];
      for (;;) {
        const page = await api.getRecommendations(scanId, all.length, 500);
        all.push(...page.items);
        if (page.items.length === 0 || all.length >= page.total) break;
      }
      if (alive) setCandidates(all);
    })().catch(() => {
      if (alive) setCandidates([]);
    });
    return () => {
      alive = false;
    };
  }, [api, scanId, withCleanup]);

  const crumbName = (crumb: Crumb, index: number) =>
    index === 0 ? (rootName ?? crumb.name ?? '') : (crumb.name ?? '');
  const lastIndex = trail.length - 1;
  const currentName = crumbName(trail[lastIndex] ?? { id: rootId, name: null }, lastIndex);

  const sortedKids = [...(tree?.children ?? [])].sort((a, b) => b.data.bytes - a.data.bytes);
  const activeItem = byKey.get(hoverKey ?? focusKey ?? '');
  // Sin nada señalado, el panel muestra el bloque mayor de la carpeta (como la maqueta).
  const shown = activeItem ?? sortedKids[0] ?? tree;

  const openInExplorer = (nodeId: NodeId) => {
    setOpenError(false);
    // El backend resuelve la ruta desde el árbol del escaneo; aquí solo viajan ids.
    void Promise.resolve()
      .then(() => api.openInExplorer(scanId, nodeId))
      .catch(() => setOpenError(true));
  };

  const sendToBin = (nodeId: NodeId) => {
    setRecycle({ status: 'working', nodeId });
    // Solo el id: el backend resuelve la ruta, la enseña en su diálogo nativo y la revalida.
    void Promise.resolve()
      .then(() => api.expertRecycle(scanId, [nodeId]))
      .then(
        (report) => {
          setRecycle({ status: 'done', nodeId, report });
          if (report.moved_to_recycle_bin_bytes > 0 || report.items.some(movedToBin)) {
            setSent((prev) => new Set(prev).add(nodeId));
            onMoved?.();
          }
        },
        (e: unknown) => {
          if (e instanceof IpcError && e.code === 'Cancelled') {
            setRecycle({ status: 'cancelled', nodeId });
          } else {
            setRecycle({
              status: 'error',
              nodeId,
              reason: e instanceof IpcError ? e.message : '',
            });
          }
        },
      );
  };

  let detail: ReactNode = null;
  if (shown !== undefined && shown !== null) {
    const d = shown.data;
    const share = percentOf(d.bytes, parentBytes(shown));
    const nodeId = d.isOthers || d.protectedZone ? null : (d.node?.id ?? null);
    const match =
      nodeId === null || !withCleanup || d.excluded
        ? undefined
        : candidates.find((c) => c.node_id === nodeId && !c.protected);
    // Ruta del bloque: las carpetas por las que se entró y los ancestros dentro de la vista.
    const above = trail.slice(0, -1).map((crumb, i) => crumbName(crumb, i));
    const within = shown
      .ancestors()
      .reverse()
      .filter((n) => !n.data.isOthers)
      .map((n) => n.data.name);
    const pathText = joinPath([...above, ...within]);
    const parentName = shown.parent?.data.name ?? currentName;
    // Modo experto (REQ-091): el nodo en sí, también si es zona protegida de Datos del usuario.
    const expertNode = expertMode && !d.isOthers ? d.node : null;
    const canSend = expertNode !== null && sendable(expertNode, rootId) && !sent.has(expertNode.id);
    const recycleHere = recycle !== null && recycle.nodeId === expertNode?.id ? recycle : null;
    let expertNote: MessageKey | null = null;
    // Una ruta excluida ya lleva su propia nota (REQ-097).
    if (expertNode !== null && expertNode.excluded !== true) {
      if (expertNode.tier === 'system') expertNote = 'expert.systemLocked';
      else if (expertNode.contains_system === true) expertNote = 'expert.containsSystem';
      else if (expertNode.tier === 'user_data') expertNote = 'expert.userData';
    }
    let cleanup: ReactNode = null;
    if (match !== undefined) {
      if (match.actionability.kind !== 'executable') {
        cleanup = (
          <p className="explorer-detail-note">
            {t('explorer.guideOnly')}{' '}
            <button type="button" className="explorer-detail-link" onClick={onGoToCleanup}>
              {t('explorer.goToCleanup')}
            </button>
          </p>
        );
      } else if (queued.includes(match.id) || defaultSelection([match]).has(match.id)) {
        cleanup = (
          <p className="explorer-detail-note">
            {t('explorer.alreadyQueued')}{' '}
            <button type="button" className="explorer-detail-link" onClick={onGoToCleanup}>
              {t('explorer.goToCleanup')}
            </button>
          </p>
        );
      } else {
        cleanup = (
          <button
            type="button"
            className="btn explorer-detail-add"
            onClick={() => onAddToCleanup?.(match.id)}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true" className="explorer-detail-add-icon">
              <path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.5 8.5h6l.5-8.5M7 7v4M9 7v4" />
            </svg>
            {t('explorer.addToCleanup')}
          </button>
        );
      }
    }
    const categoryText =
      match === undefined
        ? t(CATEGORY_LABEL[d.category])
        : t('explorer.ruleSuffix', {
            category: t(CATEGORY_LABEL[d.category]),
            rule: untrustedLabel(ruleName(match, lang, t)),
          });
    detail = (
      <aside
        className="explorer-detail"
        aria-label={t('explorer.details')}
        onMouseEnter={cancelHoverClear}
        onMouseLeave={() => setHoverKey(null)}
      >
        <div className="explorer-detail-head">
          <p className="explorer-detail-cat">
            <span className="explorer-swatch" data-category={d.category} aria-hidden="true" />
            {categoryText}
          </p>
          <p className="explorer-detail-name">
            {d.isOthers ? labelOf(d) : <UntrustedText value={d.name} />}
          </p>
          <p className="explorer-detail-path">
            <UntrustedText value={pathText} />
          </p>
          <dl className="explorer-detail-figures">
            <div>
              <dt>{t('summary.colSize')}</dt>
              <dd className="num">{bytes(d.bytes)}</dd>
            </div>
            {shown.parent !== null && (
              <div>
                <dt>{t('explorer.shareOf', { name: untrustedLabel(parentName) })}</dt>
                <dd className="num">{`${number(share, 1)} %`}</dd>
              </div>
            )}
          </dl>
          {shown.parent !== null && (
            <span className="explorer-detail-meter" aria-hidden="true">
              <i
                className="explorer-swatch explorer-meter-fill"
                data-category={d.category}
                style={{ inlineSize: `${Math.min(100, share)}%` }}
              />
            </span>
          )}
          {d.isOthers && <p className="explorer-detail-note">{t('explorer.othersNote')}</p>}
          {d.protectedZone && expertNote === null && (
            <p className="explorer-detail-note explorer-detail-locked">{t('explorer.protected')}</p>
          )}
          {d.excluded && (
            <p className="explorer-detail-note explorer-detail-excluded">
              {t('explorer.excludedNote')}
            </p>
          )}
          {expertNote !== null && (
            <p className="explorer-detail-note explorer-detail-locked">{t(expertNote)}</p>
          )}
          {(cleanup !== null || canSend || (canOpen && nodeId !== null)) && (
            <div className="explorer-detail-actions">
              {cleanup}
              {canSend && expertNode !== null && (
                <button
                  type="button"
                  className="btn btn-danger"
                  disabled={recycle?.status === 'working'}
                  onClick={() => sendToBin(expertNode.id)}
                >
                  {recycleHere?.status === 'working' ? t('expert.recycling') : t('expert.recycle')}
                </button>
              )}
              {canOpen && nodeId !== null && (
                <button
                  type="button"
                  className={cleanup !== null ? 'btn btn-ghost' : 'btn'}
                  onClick={() => openInExplorer(nodeId)}
                >
                  <svg viewBox="0 0 16 16" aria-hidden="true" className="explorer-detail-add-icon">
                    <path d="M2 4.5h4l1.5 1.5H14v6.5H2z" />
                  </svg>
                  {t('explorer.openInExplorer')}
                </button>
              )}
            </div>
          )}
          {openError && (
            <p className="explorer-detail-note" role="alert">
              {t('explorer.openFailed')}
            </p>
          )}
          {recycleHere !== null && recycleHere.status !== 'working' && (
            <RecycleMessage recycle={recycleHere} />
          )}
        </div>
        <div className="explorer-detail-body">
          {sortedKids.length > 0 && (
            <>
              <h2 className="explorer-detail-heading">
                {t('explorer.contentOf', {
                  name: untrustedLabel(currentName),
                  size: bytes(tree?.data.bytes ?? 0),
                })}
              </h2>
              <ul className="explorer-detail-list">
                {sortedKids.map((child) => (
                  <li
                    key={child.data.key}
                    data-on={child.data.key === activeItem?.data.key ? 'true' : 'false'}
                  >
                    <span
                      className="explorer-swatch"
                      data-category={child.data.category}
                      aria-hidden="true"
                    />
                    <span className="explorer-detail-child">
                      {child.data.isOthers ? (
                        labelOf(child.data)
                      ) : (
                        <UntrustedText value={child.data.name} />
                      )}
                      {child.data.protectedZone && (
                        <svg
                          viewBox="0 0 14 14"
                          className="explorer-detail-lock"
                          aria-label={t('explorer.protected')}
                        >
                          <rect x="2" y="6.5" width="10" height="7" />
                          <path d="M4.5 6.5V4.5a2.5 2.5 0 0 1 5 0v2" fill="none" />
                        </svg>
                      )}
                      {child.data.excluded && (
                        <span className="explorer-excluded-mark">{t('explorer.excluded')}</span>
                      )}
                    </span>
                    <span className="num">{bytes(child.data.bytes)}</span>
                    <span className="explorer-detail-pct">
                      {`${number(percentOf(child.data.bytes, tree?.data.bytes ?? 0), 1)} %`}
                    </span>
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>
        <p className="explorer-detail-hint">
          <kbd>{t('explorer.keyEnter')}</kbd> {t('explorer.hintEnter')} ·{' '}
          <kbd>{t('explorer.keyBack')}</kbd> {t('explorer.hintUp')} · <kbd>{'←'}</kbd>
          <kbd>{'→'}</kbd> {t('explorer.hintMove')}
        </p>
      </aside>
    );
  }

  // Leyenda: las categorías que hay en la vista, en el orden fijo de la paleta.
  const present = new Set(
    (tree?.descendants() ?? []).filter((item) => item.depth > 0).map((item) => item.data.category),
  );
  const legend = (Object.keys(CATEGORY_LABEL) as Category[]).filter((c) => present.has(c));

  const rootBytes = datum?.bytes ?? 0;
  return (
    <section className="explorer" aria-label={t('explorer.label')}>
      <div className="explorer-bar">
        <nav aria-label={t('explorer.breadcrumbs')}>
          <ol className="explorer-crumbs">
            <li>
              <button
                type="button"
                className="explorer-up"
                aria-label={t('explorer.upLevel')}
                disabled={trail.length < 2}
                onClick={up}
              >
                <svg viewBox="0 0 12 12" aria-hidden="true">
                  <path d="M6 10V2M2.5 5.5 6 2l3.5 3.5" />
                </svg>
              </button>
            </li>
            {trail.map((crumb, index) => {
              const last = index === trail.length - 1;
              return (
                <li key={`${crumb.id}-${index}`}>
                  <button
                    type="button"
                    aria-current={last ? 'location' : undefined}
                    disabled={last}
                    onClick={() => goTo(index, `n${trail[index + 1]?.id ?? ''}`)}
                  >
                    <UntrustedText value={crumbName(crumb, index)} />
                  </button>
                </li>
              );
            })}
          </ol>
        </nav>
        {onFindDuplicates !== undefined && (
          <button type="button" className="btn btn-sm" onClick={onFindDuplicates}>
            {t('duplicates.find')}
          </button>
        )}
        <Segmented
          className="explorer-modes"
          label={t('explorer.modeLabel')}
          value={mode}
          onChange={setMode}
          options={[
            { value: 'treemap', label: t('explorer.treemap') },
            { value: 'sunburst', label: t('explorer.sunburst') },
          ]}
        />
      </div>

      {loaded.status === 'loading' && <StateMessage kind="loading" title={t('explorer.loading')} />}
      {loaded.status === 'error' && <StateMessage kind="error" title={t('explorer.error')} />}

      {datum !== null && tree !== null && (
        <div className="explorer-main" ref={main}>
          <div className="explorer-chart">
            <div className="explorer-frame" ref={frame} role="presentation" onKeyDown={onKeyDown}>
              <svg
                className="explorer-svg"
                data-mode={mode}
                role="group"
                aria-label={t('explorer.chartLabel', { size: bytes(rootBytes) })}
                viewBox={
                  mode === 'sunburst'
                    ? `${-stage.width / 2} ${-stage.height / 2} ${stage.width} ${stage.height}`
                    : `0 0 ${stage.width} ${stage.height}`
                }
              >
                <defs>
                  <pattern
                    id={`${patternId}-protected`}
                    width="6"
                    height="6"
                    patternUnits="userSpaceOnUse"
                    patternTransform="rotate(135)"
                  >
                    <line x1="0" y1="0" x2="0" y2="6" className="explorer-hatch" />
                  </pattern>
                  {colorPatterns &&
                    Object.entries(CATEGORY_PATTERN).map(([category, spec]) => (
                      <pattern
                        key={category}
                        id={`${patternId}-cat-${category}`}
                        width={spec.size}
                        height={spec.size}
                        patternUnits="userSpaceOnUse"
                        patternTransform={`rotate(${spec.rotate})`}
                      >
                        {spec.kind === 'dot' ? (
                          <circle
                            cx={spec.size / 2}
                            cy={spec.size / 2}
                            r="1.2"
                            className="explorer-pattern-dot"
                          />
                        ) : (
                          <>
                            <line
                              x1="0"
                              y1="0"
                              x2="0"
                              y2={spec.size}
                              className="explorer-pattern-line"
                            />
                            {spec.kind === 'cross' && (
                              <line
                                x1="0"
                                y1="0"
                                x2={spec.size}
                                y2="0"
                                className="explorer-pattern-line"
                              />
                            )}
                          </>
                        )}
                      </pattern>
                    ))}
                </defs>
                {sunburst?.arcs.map((arc) => (
                  <g key={arc.key}>
                    <path d={arc.path} {...blockProps(arc.item)} />
                    {colorPatterns && CATEGORY_PATTERN[arc.item.data.category] !== undefined && (
                      <path
                        d={arc.path}
                        fill={`url(#${patternId}-cat-${arc.item.data.category})`}
                        className="explorer-overlay"
                        aria-hidden="true"
                      />
                    )}
                    {arc.item.data.protectedZone && (
                      <path
                        d={arc.path}
                        fill={`url(#${patternId}-protected)`}
                        className="explorer-overlay"
                        aria-hidden="true"
                      />
                    )}
                    {arc.item.data.protectedZone && arc.length >= MIN_LOCK && (
                      <Lock x={arc.cx} y={arc.cy} title={t('explorer.protected')} />
                    )}
                  </g>
                ))}
                {tiles?.tiles.map((tile) => {
                  const d = tile.item.data;
                  const label = tileLabel(tile, labelOf(d), bytes(d.bytes));
                  return (
                    <g key={tile.key}>
                      <rect
                        x={tile.x}
                        y={tile.y}
                        width={tile.width}
                        height={tile.height}
                        {...blockProps(tile.item)}
                      />
                      {colorPatterns && CATEGORY_PATTERN[d.category] !== undefined && (
                        <rect
                          x={tile.x}
                          y={tile.y}
                          width={tile.width}
                          height={tile.height}
                          fill={`url(#${patternId}-cat-${d.category})`}
                          className="explorer-overlay"
                          aria-hidden="true"
                        />
                      )}
                      {d.protectedZone && (
                        <rect
                          x={tile.x}
                          y={tile.y}
                          width={tile.width}
                          height={tile.height}
                          fill={`url(#${patternId}-protected)`}
                          className="explorer-overlay"
                          aria-hidden="true"
                        />
                      )}
                      {label !== null && (
                        <text
                          x={label.x}
                          y={label.y}
                          className={`explorer-label explorer-label-${label.kind}`}
                          data-category={d.category}
                          aria-hidden="true"
                        >
                          {label.name}
                          {label.size !== null && (
                            <tspan x={tile.x + tile.width - 8} textAnchor="end">
                              {label.size}
                            </tspan>
                          )}
                        </text>
                      )}
                      {d.protectedZone && tile.width >= MIN_LOCK && tile.height >= MIN_LOCK && (
                        <Lock
                          x={tile.x + tile.width - 12}
                          y={tile.y + tile.height - 12}
                          title={t('explorer.protected')}
                        />
                      )}
                    </g>
                  );
                })}
                {mode === 'sunburst' && (
                  <g className="explorer-center" aria-hidden="true">
                    <text y="-4" textAnchor="middle" className="explorer-center-size">
                      {bytes(rootBytes)}
                    </text>
                    <text y="16" textAnchor="middle" className="explorer-center-name">
                      {untrustedLabel(
                        crumbName(
                          trail[trail.length - 1] ?? { id: rootId, name: null },
                          trail.length - 1,
                        ),
                      ).slice(0, 20)}
                    </text>
                  </g>
                )}
              </svg>
            </div>
            {legend.length > 0 && (
              <ul className="explorer-legend" aria-label={t('explorer.legend')}>
                {legend.map((c) => (
                  <li key={c}>
                    <span className="explorer-swatch" data-category={c} aria-hidden="true" />
                    {t(CATEGORY_LABEL[c])}
                  </li>
                ))}
              </ul>
            )}
          </div>
          {detail}
        </div>
      )}
    </section>
  );
}

function movedToBin(item: ManualReportDto['items'][number]): boolean {
  return isInRecycleBin(item.result);
}

/** Lo que pasó con «Enviar a la Papelera» (REQ-091). */
function RecycleMessage({ recycle }: { recycle: Exclude<Recycle, { status: 'working' }> }) {
  const { t, bytes, number } = useI18n();
  if (recycle.status === 'cancelled') {
    return (
      <p className="explorer-detail-note" role="status">
        {t('expert.recycleCancelled')}
      </p>
    );
  }
  if (recycle.status === 'error') {
    return (
      <p className="explorer-detail-note" role="alert">
        <UntrustedText value={t('expert.recycleError', { reason: recycle.reason })} />
      </p>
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
    <p className="explorer-detail-note" role="status">
      {parts.filter((part) => part !== null).join(' ')}
    </p>
  );
}
