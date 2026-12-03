import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import type { KeyboardEvent, ReactNode } from 'react';
import type { HierarchyNode } from 'd3-hierarchy';

import { useI18n, type MessageKey } from '../../i18n';
import type { CandidateDto, Category, IpcApi, NodeId, NodeView } from '../../ipc/types';
import { defaultSelection } from '../cleanup/cleanup-model';
import { StateMessage } from '../../components/StateMessage';
import { UntrustedText } from '../../lib/UntrustedText';
import { useColorPatterns } from '../../lib/color-patterns';
import { untrustedLabel } from '../../lib/untrusted-text';
import {
  SUNBURST_SIZE,
  TREEMAP_HEIGHT,
  TREEMAP_WIDTH,
  VISIBLE_DEPTH,
  buildDatum,
  canEnter,
  sunburstLayout,
  treemapLayout,
  type Datum,
  type SizeMode,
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
}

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

const MIN_LABEL_RECT = { width: 72, height: 28 };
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
}: ExplorerProps) {
  const { t, bytes, number } = useI18n();
  const patternId = useId();
  const [colorPatterns] = useColorPatterns();
  const [mode, setMode] = useState<Mode>('sunburst');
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
    () => (loaded.status === 'ready' ? buildDatum(loaded.view, sizeMode, IS_PROTECTED) : null),
    [loaded, sizeMode],
  );
  const sunburst = useMemo(
    () => (datum !== null && mode === 'sunburst' ? sunburstLayout(datum) : null),
    [datum, mode],
  );
  const tiles = useMemo(
    () => (datum !== null && mode === 'treemap' ? treemapLayout(datum) : null),
    [datum, mode],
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
    return d.protectedZone ? `${base}. ${t('explorer.protected')}` : base;
  };

  const blockProps = (item: HierarchyNode<Datum>) => {
    const d = item.data;
    const enterable = canEnter(d);
    return {
      'data-key': d.key,
      'data-category': d.category,
      'data-others': d.isOthers ? 'true' : undefined,
      'data-protected': d.protectedZone ? 'true' : undefined,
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

  const activeItem = byKey.get(hoverKey ?? focusKey ?? '');
  const shown = activeItem ?? tree;
  let detail: ReactNode = null;
  if (shown !== undefined && shown !== null) {
    const d = shown.data;
    const share = percentOf(d.bytes, parentBytes(shown));
    const children = [...(tree?.children ?? [])].sort((a, b) => b.data.bytes - a.data.bytes);
    const nodeId = d.isOthers || d.protectedZone ? null : (d.node?.id ?? null);
    const match =
      nodeId === null || !withCleanup
        ? undefined
        : candidates.find((c) => c.node_id === nodeId && !c.protected);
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
            {t(CATEGORY_LABEL[d.category])}
          </p>
          <p className="explorer-detail-name">
            {d.isOthers ? labelOf(d) : <UntrustedText value={d.name} />}
          </p>
          <dl className="explorer-detail-figures">
            <div>
              <dt>{t('summary.colSize')}</dt>
              <dd className="num">{bytes(d.bytes)}</dd>
            </div>
            {shown.parent !== null && (
              <div>
                <dt>{t('explorer.shareLabel')}</dt>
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
          {d.protectedZone && (
            <p className="explorer-detail-note explorer-detail-locked">{t('explorer.protected')}</p>
          )}
        </div>
        {cleanup !== null && <div className="explorer-detail-cleanup">{cleanup}</div>}
        {children.length > 0 && (
          <ul className="explorer-detail-list">
            {children.map((child) => (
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
                </span>
                <span className="num">{bytes(child.data.bytes)}</span>
                <span className="explorer-detail-pct">
                  {`${number(percentOf(child.data.bytes, tree?.data.bytes ?? 0), 1)} %`}
                </span>
              </li>
            ))}
          </ul>
        )}
      </aside>
    );
  }

  // Leyenda: las categorías que hay en la vista, en el orden fijo de la paleta.
  const present = new Set(
    (tree?.descendants() ?? []).filter((item) => item.depth > 0).map((item) => item.data.category),
  );
  const legend = (Object.keys(CATEGORY_LABEL) as Category[]).filter((c) => present.has(c));

  const rootBytes = datum?.bytes ?? 0;
  const crumbName = (crumb: Crumb, index: number) =>
    index === 0 ? (rootName ?? crumb.name ?? '') : (crumb.name ?? '');

  return (
    <section className="explorer" aria-label={t('explorer.label')}>
      <div className="explorer-bar">
        <nav aria-label={t('explorer.breadcrumbs')}>
          <ol className="explorer-crumbs">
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
        <div role="group" aria-label={t('explorer.modeLabel')} className="explorer-modes">
          {(['sunburst', 'treemap'] as const).map((m) => (
            <button key={m} type="button" aria-pressed={mode === m} onClick={() => setMode(m)}>
              {t(m === 'sunburst' ? 'explorer.sunburst' : 'explorer.treemap')}
            </button>
          ))}
        </div>
      </div>

      {loaded.status === 'loading' && <StateMessage kind="loading" title={t('explorer.loading')} />}
      {loaded.status === 'error' && <StateMessage kind="error" title={t('explorer.error')} />}

      {datum !== null && tree !== null && (
        <div className="explorer-main">
          <div className="explorer-chart">
            <div className="explorer-frame" ref={frame} role="presentation" onKeyDown={onKeyDown}>
              <svg
                className="explorer-svg"
                data-mode={mode}
                role="group"
                aria-label={t('explorer.chartLabel', { size: bytes(rootBytes) })}
                viewBox={
                  mode === 'sunburst'
                    ? `${-SUNBURST_SIZE / 2} ${-SUNBURST_SIZE / 2} ${SUNBURST_SIZE} ${SUNBURST_SIZE}`
                    : `0 0 ${TREEMAP_WIDTH} ${TREEMAP_HEIGHT}`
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
                  const showLabel =
                    tile.item.children === undefined &&
                    tile.width >= MIN_LABEL_RECT.width &&
                    tile.height >= MIN_LABEL_RECT.height;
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
                      {showLabel && (
                        <text
                          x={tile.x + 6}
                          y={tile.y + 16}
                          className="explorer-label"
                          data-category={d.category}
                          aria-hidden="true"
                        >
                          {labelOf(d)}
                          <tspan x={tile.x + 6} dy="13">
                            {bytes(d.bytes)}
                          </tspan>
                        </text>
                      )}
                      {d.protectedZone && tile.width >= MIN_LOCK && tile.height >= MIN_LOCK && (
                        <Lock
                          x={tile.x + tile.width - 12}
                          y={tile.y + 12}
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
                    <text y="12" textAnchor="middle" className="explorer-center-name">
                      {untrustedLabel(
                        crumbName(
                          trail[trail.length - 1] ?? { id: rootId, name: null },
                          trail.length - 1,
                        ),
                      ).slice(0, 14)}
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
