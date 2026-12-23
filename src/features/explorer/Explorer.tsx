import { useEffect, useMemo, useRef, useState } from 'react';

import { Segmented } from '../../components/Segmented';
import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import { IpcError, type CandidateDto, type Category, type IpcApi } from '../../ipc/types';
import type { NodeId, NodeView, OthersView } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { DetailPanel, movedToBin, type Recycle } from './DetailPanel';
import { SmallItems } from './SmallItems';
import {
  buildDatum,
  buildIndex,
  canEnter,
  TREEMAP_DEPTH,
  VISIBLE_DEPTH,
  type Entry,
  type Mode,
  type SizeMode,
} from './layout';
import { GAP_TOPIC } from '../help/guide';
import { useHelp } from '../help/help-context';
import { MapChart } from './MapChart';
import { CATEGORY_LABEL } from './text';
import './explorer.css';

export interface ExplorerProps {
  api: IpcApi;
  scanId: number;
  /** Nodo desde el que se explora (la raíz del disco). */
  rootId: NodeId;
  /** Carpeta en la que se abre, con las que la contienen desde la raíz (REQ-025). */
  start?: { rootName: string; folders: readonly { id: NodeId; name: string }[] };
  sizeMode?: SizeMode;
  /** Lo que usa el disco según Windows, para decir en qué se diferencia del mapa (REQ-021). */
  usedBytes?: number;
  /** Candidatos ya añadidos a la limpieza desde aquí (por id de candidato). */
  queued?: readonly number[];
  picked?: readonly number[] | null;
  cleaned?: readonly number[];
  /** Cambia cuando el motor renumera los candidatos: los leídos antes ya no valen. */
  revision?: number;
  /** Sin esta función el panel no ofrece nada de limpieza ni consulta candidatos. */
  onAddToCleanup?: (candidateId: number) => void;
  onGoToCleanup?: () => void;
  /** Ofrecer «Abrir en el Explorador» (el backend comprueba que la ruta aún existe). */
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

/** Separador de rutas de Windows. */
const SEP = String.fromCharCode(92);
/** Por debajo de esta parte del disco, la diferencia con el mapa no se cuenta. */
const GAP_SHARE = 0.005;

/** Une nombres en una ruta de Windows; la raíz de un disco ya termina en barra. */
function joinPath(parts: readonly string[]): string {
  let out = '';
  for (const part of parts) {
    if (out !== '' && !out.endsWith(SEP)) out += SEP;
    out += part;
  }
  return out;
}

interface Crumb {
  id: NodeId;
  /** `null` en la raíz hasta que llega su nombre. */
  name: string | null;
}

/** A dónde se va: las carpetas desde la raíz y la pieza en la que se aterriza. */
interface Place {
  trail: readonly Crumb[];
  arrive: string | null;
  /** Al llegar, la pieza queda además seleccionada. */
  select: boolean;
}

/** Al cambiar de análisis o de raíz se rehace el estado interno (miga, nodo cargado) con `key`. */
export function Explorer(props: ExplorerProps) {
  return (
    <ExplorerView
      key={`${props.scanId}:${props.rootId}:${props.start?.folders.at(-1)?.id ?? ''}`}
      {...props}
    />
  );
}

function ExplorerView({
  api,
  scanId,
  rootId,
  start,
  sizeMode = 'disk',
  usedBytes,
  queued = [],
  picked = null,
  cleaned = [],
  revision = 0,
  onAddToCleanup,
  onGoToCleanup,
  canOpen = true,
  expertMode = false,
  onFindDuplicates,
  onMoved,
}: ExplorerProps) {
  const { t, bytes } = useI18n();
  const help = useHelp();
  const [mode, setMode] = useState<Mode>('treemap');
  const [target, setTarget] = useState<Place>({
    trail: [{ id: rootId, name: start?.rootName ?? null }, ...(start?.folders ?? [])],
    arrive: null,
    select: false,
  });
  // Lo que se ve: sigue en pantalla hasta que llega la carpeta nueva (REQ-016).
  const [held, setHeld] = useState<{ place: Place; view: NodeView } | null>(null);
  const [failed, setFailed] = useState<string | true | null>(null);
  const [candidates, setCandidates] = useState<readonly CandidateDto[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const [openError, setOpenError] = useState(false);
  /** La lista de lo que agrupa un bloque de elementos pequeños, si está abierta. */
  const [listed, setListed] = useState<{
    folder: string;
    trail: Crumb[];
    items: readonly NodeView[] | null | false;
    rest?: OthersView;
  } | null>(null);
  const [recycle, setRecycle] = useState<Recycle | null>(null);
  const section = useRef<HTMLElement>(null);
  /** Coming back from the small items: the focus returns to the link that opened them. */
  const leftList = useRef(false);
  useEffect(() => {
    if (listed !== null || !leftList.current) return;
    leftList.current = false;
    const target =
      section.current?.querySelector<HTMLElement>('[data-focus="list-small"]') ??
      section.current?.querySelector<HTMLElement>('.explorer-detail-name');
    target?.focus();
  }, [listed]);
  /** Nodos ya enviados a la Papelera en esta vista: no se ofrecen otra vez. */
  const [sent, setSent] = useState<ReadonlySet<NodeId>>(() => new Set());

  useEffect(() => {
    let alive = true;
    const last = target.trail[target.trail.length - 1];
    if (last === undefined) return undefined;
    api.getNode(scanId, last.id, VISIBLE_DEPTH).then(
      ({ root }) => {
        if (!alive) return;
        setHeld({ place: target, view: root });
        setListed(null);
        setHover(null);
        setOpenError(false);
        setSelected(target.select ? target.arrive : null);
      },
      () => {
        if (alive) setFailed(last.name ?? true);
      },
    );
    return () => {
      alive = false;
    };
  }, [api, scanId, target]);

  const go = (place: Place) => {
    setFailed(null);
    setTarget(place);
  };
  const place = held?.place ?? target;
  // Si una carpeta no se pudo leer, se sigue donde se estaba.
  const base = failed === null ? target : place;

  const datum = useMemo(
    () => (held === null ? null : buildDatum(held.view, sizeMode)),
    [held, sizeMode],
  );
  const index = useMemo(() => (datum === null ? null : buildIndex(datum)), [datum]);

  // Candidatos del mismo escaneo, para relacionarlos con el nodo por su id (`node_id`).
  const withCleanup = onAddToCleanup !== undefined;
  useEffect(() => {
    if (!withCleanup) return undefined;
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
      setCandidates([]);
    };
  }, [api, scanId, withCleanup, revision]);

  const bar = (
    <div className="explorer-bar">
      <nav aria-label={t('explorer.breadcrumbs')}>
        <ol className="explorer-crumbs">
          <li>
            <button
              type="button"
              className="explorer-up"
              data-tour="map-up"
              aria-label={t('explorer.upLevel')}
              disabled={base.trail.length < 2}
              onClick={() => up()}
            >
              <svg viewBox="0 0 12 12" aria-hidden="true">
                <path d="M6 10V2M2.5 5.5 6 2l3.5 3.5" />
              </svg>
            </button>
          </li>
          {place.trail.map((crumb, i) => {
            const last = i === place.trail.length - 1;
            return (
              <li key={crumb.id}>
                <button
                  type="button"
                  aria-current={last ? 'location' : undefined}
                  disabled={last}
                  onClick={() => goTo(i)}
                >
                  <UntrustedText value={crumbName(crumb, i)} />
                </button>
              </li>
            );
          })}
        </ol>
      </nav>
      {onFindDuplicates !== undefined && (
        <button type="button" className="btn-sm" onClick={onFindDuplicates}>
          {t('duplicates.find')}
        </button>
      )}
      <Segmented
        className="explorer-modes"
        label={t('explorer.modeLabel')}
        value={mode}
        onChange={(next) => {
          setMode(next);
          setHover(null);
          // El mosaico dibuja un nivel menos: lo que no se ve no puede estar seleccionado.
          const entry = selected === null ? undefined : index?.get(selected);
          if (next === 'treemap' && entry !== undefined && entry.depth > TREEMAP_DEPTH) {
            setSelected(entry.parent?.datum.key ?? null);
          }
        }}
        options={[
          { value: 'treemap', label: t('explorer.treemap') },
          { value: 'sunburst', label: t('explorer.sunburst') },
        ]}
      />
    </div>
  );

  // El nombre de la raíz llega con ella; al bajar, se guarda en la miga.
  function crumbName(crumb: Crumb, i: number): string {
    return crumb.name ?? (i === 0 && place.trail.length === 1 ? (held?.view.name ?? '') : '');
  }
  function goTo(depth: number, from: Place = place): void {
    const child = from.trail[depth + 1];
    go({
      trail: from.trail.slice(0, depth + 1),
      arrive: child === undefined ? null : `n${child.id}`,
      select: false,
    });
  }
  function up(): void {
    if (base.trail.length > 1) goTo(base.trail.length - 2, base);
  }

  if (datum === null || index === null || held === null) {
    return (
      <section className="explorer" aria-label={t('explorer.label')}>
        {bar}
        {failed === null ? (
          <StateMessage kind="loading" title={t('explorer.loading')} />
        ) : (
          <StateMessage
            kind="error"
            title={t('explorer.error')}
            action={{ label: t('state.retry'), onClick: () => go({ ...target }) }}
          />
        )}
      </section>
    );
  }

  const named = place.trail.map((crumb, i) => ({ ...crumb, name: crumbName(crumb, i) }));
  /** Migas hasta una pieza, con todas las carpetas de en medio. */
  const trailTo = (entry: Entry): Crumb[] => {
    const inner: Crumb[] = [];
    for (let at: Entry | null = entry; at !== null && at.depth > 0; at = at.parent) {
      if (at.datum.node !== null) inner.unshift({ id: at.datum.node.id, name: at.datum.name });
    }
    return [...named, ...inner];
  };
  const enter = (key: string, arrive: string | null = null) => {
    const entry = index.get(key);
    if (entry === undefined || entry.depth === 0 || !canEnter(entry.datum)) return;
    go({ trail: trailTo(entry), arrive, select: arrive !== null });
  };
  const visibleDepth = mode === 'treemap' ? TREEMAP_DEPTH : VISIBLE_DEPTH;
  /** Una fila del panel: se selecciona si está en el mapa; si no, se va a donde se vea. */
  const pick = (key: string) => {
    const entry = index.get(key);
    if (entry === undefined) return;
    if (entry.depth <= visibleDepth) setSelected(key);
    else if (entry.parent !== null) enter(entry.parent.datum.key, key);
  };

  /** Abre la lista de lo que agrupa un bloque «elementos pequeños». */
  const listSmall = (key: string) => {
    const parentEntry = index.get(key)?.parent;
    const folderNode = parentEntry?.datum.node;
    if (parentEntry === undefined || parentEntry === null || !folderNode) return;
    const trail = trailTo(parentEntry);
    setListed({
      folder: parentEntry.datum.name || (trail[trail.length - 1]?.name ?? ''),
      trail,
      items: null,
    });
    api.getNode(scanId, folderNode.id, undefined, true).then(
      ({ root: listed }) =>
        setListed((now) =>
          now?.trail === trail
            ? { ...now, items: listed.children ?? [], rest: listed.others }
            : now,
        ),
      () => setListed((now) => (now?.trail === trail ? { ...now, items: false } : now)),
    );
  };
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

  const root = index.get(datum.key)!;
  const chosen = (selected === null ? undefined : index.get(selected)) ?? root;
  const path = joinPath(
    (chosen === root ? named : trailTo(chosen)).map((crumb) => crumb.name ?? ''),
  );

  // Leyenda: lo que hay en la vista, en el orden fijo de la paleta.
  const visible = [...index.values()].filter(({ depth }) => depth > 0 && depth <= visibleDepth);
  const legend = (Object.keys(CATEGORY_LABEL) as Category[]).filter((c) =>
    visible.some(({ datum: d }) => d.category === c),
  );
  const small = visible.some(({ datum: d }) => d.isOthers);
  const locked = visible.some(({ datum: d }) => d.protectedZone);

  const gap =
    usedBytes === undefined || sizeMode !== 'disk' || place.trail.length > 1
      ? 0
      : usedBytes - datum.bytes;
  const title = untrustedLabel(datum.name);
  const parent = named[named.length - 2];
  return (
    <section
      ref={section}
      className="explorer"
      aria-label={t('explorer.label')}
      aria-busy={target !== place && failed === null}
    >
      {bar}
      {failed !== null && (
        <p role="alert" className="summary-strip" data-tone="error">
          {t('explorer.enterFailed', {
            name: failed === true ? '' : untrustedLabel(failed),
            here: title,
          })}
        </p>
      )}
      <p className="visually-hidden" aria-live="polite">
        {place.trail.length > 1 || place.arrive !== null
          ? t('explorer.level', { name: title, size: bytes(datum.bytes) })
          : ''}
      </p>
      <div className="explorer-main">
        {listed !== null && (
          <SmallItems
            folder={listed.folder}
            items={listed.items}
            rest={listed.rest}
            sizeMode={sizeMode}
            onBack={() => {
              leftList.current = true;
              setListed(null);
            }}
            onOpen={(item) =>
              go({
                trail: [...listed.trail, { id: item.id, name: item.name }],
                arrive: null,
                select: false,
              })
            }
          />
        )}
        <div className="explorer-chart" style={listed !== null ? { display: 'none' } : undefined}>
          <MapChart
            mode={mode}
            datum={datum}
            index={index}
            upName={parent === undefined ? null : (parent.name ?? '')}
            arrive={place.arrive}
            selected={selected}
            hover={hover}
            onHover={setHover}
            onSelect={setSelected}
            onEnter={enter}
            onUp={up}
          />
          <ul className="explorer-legend" aria-label={t('explorer.legend')}>
            {legend.map((c) => (
              <li key={c}>
                <span className="explorer-swatch" data-category={c} aria-hidden="true" />
                {t(CATEGORY_LABEL[c])}
              </li>
            ))}
            {small && (
              <li>
                <span className="explorer-swatch" data-small="true" aria-hidden="true" />
                {t('explorer.small')}
              </li>
            )}
            {locked && (
              <li>
                <span className="explorer-swatch" data-locked="true" aria-hidden="true" />
                {t('explorer.locked')}
              </li>
            )}
          </ul>
        </div>
        <DetailPanel
          entry={chosen}
          path={path}
          rootId={rootId}
          gap={chosen === root && Math.abs(gap) > (usedBytes ?? 0) * GAP_SHARE ? gap : 0}
          onLearnMore={() => help.open(GAP_TOPIC)}
          hover={hover}
          onHover={setHover}
          onPick={pick}
          onEnter={enter}
          onList={listSmall}
          candidates={withCleanup ? candidates : null}
          queued={queued}
          picked={picked}
          cleaned={cleaned}
          onAdd={(id) => onAddToCleanup?.(id)}
          onGoToCleanup={onGoToCleanup}
          canOpen={canOpen}
          onOpen={openInExplorer}
          openError={openError}
          expertMode={expertMode}
          recycle={recycle}
          sent={sent}
          onSend={sendToBin}
        />
      </div>
    </section>
  );
}
