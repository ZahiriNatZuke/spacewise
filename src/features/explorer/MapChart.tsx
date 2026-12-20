import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
} from 'react';

import { useI18n } from '../../i18n';
import type { Category } from '../../ipc/types';
import { usePatternsShown } from '../../lib/color-patterns';
import { untrustedLabel } from '../../lib/untrusted-text';
import type { Tint } from './color';
import { arcLabel, fit, forgetWidths, LOCK_MIN, tileLabel } from './labels';
import {
  canEnter,
  DEFAULT_STAGE,
  layout,
  pieceCenter,
  piecePath,
  radiusAt,
  ringRadii,
  type Datum,
  type Entry,
  type Geo,
  type Mode,
  type Radii,
} from './layout';
import { CATEGORY_LABEL, nameOf, shareOf } from './text';
import { frameOf, planMoves, type Scene } from './transition';

const LEVEL_MS = 360;
const REDUCED_MS = 80;
const FADE_MS = 120;
/** Por encima, fundido: mover más piezas a la vez baja de 60 fotogramas por segundo. */
const MAX_MOVING = 1200;
/** Vistas cuya primera transición ya está preparada, hasta cerrar la app. */
const warmed = new Set<Mode>();
/** Lo que se sostiene: con menos, el navegador se salta esos fotogramas y no prepara nada. */
const WARM_MS = 200;
/** Casi opaco y casi en su sitio: se dibuja como una pieza en marcha y a la vista no cambia. */
const WARM_OPACITY = '0.99';
const WARM_SHIFT = 'translate(0.06px, 0.06px)';
/** Lo que espera el resto antes de atenuarse, para que cruzar el mapa no parpadee. */
const DIM_DELAY_MS = 80;
/** Margen bajo el mapa y el panel, hasta el borde de la ventana. */
const BOTTOM_GAP = 24;
const MIN_HEIGHT = 360;
/** Alto desde el que un bloque del mosaico lleva nombre y candado. */
const TILE_LOCK_MIN = 60;
/** De la punta del puntero a su etiqueta. */
const TIP_GAP = 14;

/** Patrón por categoría, el mismo que la leyenda y la barra (`global.css`). */
const CATEGORY_PATTERN: Partial<
  Record<
    Category,
    { size: number; rotate: number; kind: 'line' | 'cross' | 'dot'; thick?: boolean }
  >
> = {
  games: { size: 6, rotate: 0, kind: 'dot' },
  apps: { size: 6, rotate: 0, kind: 'line' },
  system: { size: 6, rotate: 90, kind: 'line' },
  dev: { size: 8, rotate: 0, kind: 'cross' },
  other: { size: 6, rotate: 45, kind: 'line' },
  cache: { size: 8, rotate: 45, kind: 'cross' },
  personal: { size: 12, rotate: 0, kind: 'dot' },
  cloud: { size: 12, rotate: 45, kind: 'line', thick: true },
};

/** Las variables que usa el CSS: un valor por tema. */
function tintStyle(tint: Tint | null): CSSProperties | undefined {
  if (tint === null) return undefined;
  const both = (part: 'fill' | 'hover' | 'ink') =>
    `light-dark(${tint.light[part]}, ${tint.dark[part]})`;
  return {
    '--piece': both('fill'),
    '--piece-hover': both('hover'),
    '--piece-ink': both('ink'),
  } as CSSProperties;
}

/** Lo dibujado: dónde va cada pieza y qué es. */
interface Drawn {
  scene: Scene;
  index: ReadonlyMap<string, Entry>;
}

interface Props {
  mode: Mode;
  datum: Datum;
  index: ReadonlyMap<string, Entry>;
  /** Nombre de la carpeta de arriba; `null` en la raíz. */
  upName: string | null;
  /** Pieza que recibe el foco al llegar a esta carpeta; `null`: la primera. */
  arrive: string | null;
  selected: string | null;
  hover: string | null;
  onHover: (key: string | null) => void;
  onSelect: (key: string | null) => void;
  onEnter: (key: string) => void;
  onUp: () => void;
}

function reducedMotion(): boolean {
  return (
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

const within = (entry: Entry | null, ancestor: Entry): boolean => {
  for (let at = entry; at !== null; at = at.parent) if (at === ancestor) return true;
  return false;
};

/**
 * El mapa: mosaico o anillos. Un clic selecciona y doble clic entra (REQ-014). React pinta el
 * resultado; el cambio de nivel y lo que se señala van directos a los nodos del SVG, porque con
 * cientos de piezas un estado por fotograma no llega a tiempo.
 */
export function MapChart(props: Props) {
  const { mode, datum, index, upName, arrive, selected, hover } = props;
  const { onHover, onSelect, onEnter, onUp } = props;
  const { t, bytes, number } = useI18n();
  const colorPatterns = usePatternsShown();
  const id = useId();
  const frame = useRef<HTMLDivElement>(null);
  const svg = useRef<SVGSVGElement>(null);
  const tip = useRef<HTMLDivElement>(null);

  // El mapa y el panel llenan el alto que queda hasta el borde de la ventana.
  const [stage, setStage] = useState(DEFAULT_STAGE);
  useLayoutEffect(() => {
    const box = frame.current;
    const main = box?.closest<HTMLElement>('.explorer-main');
    if (box === null || main === null || main === undefined) return undefined;
    const measure = () => {
      const top = main.getBoundingClientRect().top;
      main.style.height = `${Math.max(MIN_HEIGHT, Math.floor(window.innerHeight - top - BOTTOM_GAP))}px`;
      const { clientWidth: width, clientHeight: height } = box;
      if (width === 0 || height === 0) return;
      setStage((was) => (was.width === width && was.height === height ? was : { width, height }));
    };
    measure();
    window.addEventListener('resize', measure);
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
    observer?.observe(box);
    return () => {
      window.removeEventListener('resize', measure);
      observer?.disconnect();
    };
  }, []);

  // Los rótulos se miden con la letra cargada, no con la de reserva.
  const [fonts, setFonts] = useState(0);
  useEffect(() => {
    let alive = true;
    void (document.fonts as FontFaceSet | undefined)?.ready.then(() => {
      if (!alive) return;
      forgetWidths();
      setFonts((n) => n + 1);
    });
    return () => {
      alive = false;
    };
  }, []);

  const radii = useMemo(() => ringRadii(stage), [stage]);
  const drawn = useMemo<Drawn>(
    () => ({
      index,
      scene: {
        mode,
        rootKey: datum.key,
        pieces: layout(datum, mode, stage),
        box: [0, 0, stage.width, stage.height],
      },
    }),
    [datum, index, mode, stage],
  );
  const { pieces } = drawn.scene;

  // Al cambiar de nivel, lo de antes se queda debajo hasta que acaba la transición.
  const [shown, setShown] = useState<{ now: Drawn; before: Drawn | null }>({
    now: drawn,
    before: null,
  });
  if (shown.now !== drawn) {
    const was = shown.now.scene;
    const moved = was.rootKey !== datum.key;
    // Si solo cambió el tamaño (la leyenda ocupa otra línea), la transición en marcha sigue.
    setShown({ now: drawn, before: was.mode !== mode ? null : moved ? shown.now : shown.before });
  }
  const before = shown.now === drawn ? shown.before : null;

  const places = useRef(new Map<string, Geo>());
  const finish = useRef<(() => void) | null>(null);
  const animated = useRef(false);
  useLayoutEffect(() => {
    const root = svg.current;
    if (root === null) return undefined;
    const byKey = (group: string) => {
      const found = new Map<string, SVGElement[]>();
      for (const el of root.querySelectorAll<SVGElement>(`${group} [data-piece]`)) {
        const key = el.dataset.piece ?? '';
        found.set(key, [...(found.get(key) ?? []), el]);
      }
      return found;
    };
    const next = drawn.scene;
    const settle = () => {
      for (const [key, elements] of byKey('.explorer-now')) {
        const geo = next.pieces.get(key);
        if (geo === undefined) continue;
        for (const el of elements) {
          el.setAttribute('d', piecePath(next.mode, geo, radii));
          el.style.opacity = '';
        }
      }
      places.current.clear();
      animated.current = false;
      root.removeAttribute('data-moving');
      const now = root.querySelector<SVGElement>('.explorer-now');
      if (now !== null) now.style.opacity = '';
    };
    if (before === null) {
      // Puede quedar una transición a medias, con sitios y opacidades intermedios.
      if (animated.current) settle();
      return undefined;
    }

    animated.current = true;
    let raf = 0;
    const done = () => {
      cancelAnimationFrame(raf);
      finish.current = null;
      settle();
      setShown((was) => (was.now === drawn ? { now: drawn, before: null } : was));
    };
    const run = (duration: number, paint: (at: number) => void) => {
      // El reloj arranca con el primer fotograma: si dibujar el nivel tarda, no se come el principio.
      let start: number | null = null;
      const tick = (now: number) => {
        start ??= now;
        const at = (now - start) / duration;
        if (at >= 1) {
          done();
          return;
        }
        paint(at);
        raf = requestAnimationFrame(tick);
      };
      paint(0);
      raf = requestAnimationFrame(tick);
    };
    finish.current = done;

    // Si otra transición iba a medias, se sigue desde donde estaba cada pieza.
    const from = new Map(before.scene.pieces);
    for (const [key, geo] of places.current) if (from.has(key)) from.set(key, geo);
    const reduced = reducedMotion();
    const moves = reduced ? null : planMoves({ ...before.scene, pieces: from }, next);
    const ghosts = byKey('.explorer-before');
    if (moves === null || moves.length > MAX_MOVING) {
      const now = root.querySelector<SVGElement>('.explorer-now');
      run(reduced ? REDUCED_MS : FADE_MS, (at) => {
        if (now !== null) now.style.opacity = at.toFixed(3);
      });
    } else {
      root.setAttribute('data-moving', 'true');
      const current = byKey('.explorer-now');
      for (const [key, elements] of ghosts) {
        if (next.pieces.has(key)) for (const el of elements) el.style.display = 'none';
      }
      const moving = moves.map((move) => ({
        move,
        elements: (move.kind === 'out' ? ghosts : current).get(move.key) ?? [],
      }));
      run(LEVEL_MS, (at) => {
        for (const { move, elements } of moving) {
          const { geo, opacity } = frameOf(move, at);
          places.current.set(move.key, geo);
          const path = opacity === 0 ? '' : piecePath(next.mode, geo, radii);
          for (const el of elements) {
            el.setAttribute('d', path);
            if (move.kind !== 'stay') el.style.opacity = opacity.toFixed(3);
          }
        }
      });
    }
    return () => {
      cancelAnimationFrame(raf);
      finish.current = null;
    };
    // `radii` cambia siempre con `drawn` (los dos salen del escenario).
  }, [drawn, before, radii]);

  // La tarjeta gráfica prepara cada forma de dibujar la primera vez que hace falta, y tarda unos
  // 100 ms: se adelanta al abrir el mapa, en vez de pararse a mitad de la primera transición.
  useEffect(() => {
    const root = svg.current;
    if (root === null || warmed.has(mode) || pieces.size === 0 || reducedMotion()) return undefined;
    const touched: SVGElement[] = [];
    const clear = () => {
      for (const el of touched) {
        el.style.transform = '';
        // Una transición que haya empezado ya manda sobre la opacidad.
        if (el.style.opacity === WARM_OPACITY) el.style.opacity = '';
      }
    };
    const raf = requestAnimationFrame(() => {
      if (root.hasAttribute('data-moving')) return;
      for (const el of root.querySelectorAll<SVGElement>('.explorer-now [data-piece]')) {
        el.style.opacity = WARM_OPACITY;
        el.style.transform = WARM_SHIFT;
        touched.push(el);
      }
    });
    const timer = setTimeout(() => {
      warmed.add(mode);
      clear();
    }, WARM_MS);
    return () => {
      cancelAnimationFrame(raf);
      clearTimeout(timer);
      clear();
    };
  }, [mode, pieces]);

  // Foco: con el ratón no se ve; con el teclado es una forma propia sobre la pieza (REQ-017).
  const [focusKey, setFocusKey] = useState<string | null>(null);
  const [ring, setRing] = useState(false);
  const keyboard = useRef(false);
  useEffect(() => {
    const key = () => {
      keyboard.current = true;
    };
    const pointer = () => {
      keyboard.current = false;
      setRing(false);
    };
    document.addEventListener('keydown', key, true);
    document.addEventListener('pointerdown', pointer, true);
    return () => {
      document.removeEventListener('keydown', key, true);
      document.removeEventListener('pointerdown', pointer, true);
    };
  }, []);

  const firstKey = datum.kids.find((kid) => pieces.has(kid.key))?.key ?? null;
  const tabStop = focusKey !== null && pieces.has(focusKey) ? focusKey : firstKey;
  const focus = (key: string | undefined) => {
    if (key === undefined) return;
    frame.current?.querySelector<SVGElement>(`[data-key="${key}"]`)?.focus({ preventScroll: true });
  };
  // Al llegar a otra carpeta el foco va a su primera pieza, o a aquella de la que se sale.
  const arrived = useRef(datum.key);
  useEffect(() => {
    if (arrived.current === datum.key) return;
    arrived.current = datum.key;
    focus((arrive !== null && pieces.has(arrive) ? arrive : firstKey) ?? undefined);
  }, [datum.key, arrive, firstKey, pieces]);

  const siblingsOf = (entry: Entry) =>
    (entry.parent?.datum.kids ?? []).filter((kid) => pieces.has(kid.key));

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Backspace' || event.key === 'Escape') {
      if (upName === null) return;
      event.preventDefault();
      onUp();
      return;
    }
    const key = (event.target as Element).getAttribute('data-key');
    const entry = key === null ? undefined : index.get(key);
    if (key === null || entry === undefined) return;
    const row = siblingsOf(entry);
    const at = row.indexOf(entry.datum);
    const kid = entry.datum.kids.find((k) => pieces.has(k.key));
    const steps: Record<string, () => void> = {
      Enter: () => (canEnter(entry.datum) ? onEnter(key) : onSelect(key)),
      ' ': () => onSelect(key),
      ArrowRight: () => focus(row[(at + 1) % row.length]?.key),
      ArrowLeft: () => focus(row[(at + row.length - 1) % row.length]?.key),
      ArrowDown: () => focus(kid?.key),
      ArrowUp: () => focus(entry.depth > 1 ? entry.parent?.datum.key : undefined),
      Home: () => focus(row[0]?.key),
      End: () => focus(row[row.length - 1]?.key),
    };
    const step = steps[event.key];
    if (step === undefined) return;
    event.preventDefault();
    setRing(true);
    step();
  };

  const keyAt = (event: { target: EventTarget }) =>
    (event.target as Element).closest('[data-key]')?.getAttribute('data-key') ?? null;

  const placeTip = (x: number, y: number) => {
    const el = tip.current;
    const box = frame.current;
    if (el === null || box === null) return;
    const left = Math.max(0, Math.min(x + TIP_GAP, box.clientWidth - el.offsetWidth));
    const below = y + TIP_GAP;
    // Si abajo no cabe, va encima del puntero: nunca debajo de él.
    const top = below + el.offsetHeight > box.clientHeight ? y - TIP_GAP - el.offsetHeight : below;
    el.style.transform = `translate(${Math.round(left)}px, ${Math.round(Math.max(0, top))}px)`;
  };
  const pointer = useRef<[number, number]>([0, 0]);
  const onPointerMove = (event: PointerEvent) => {
    if (svg.current?.hasAttribute('data-moving')) return;
    const box = frame.current?.getBoundingClientRect();
    pointer.current = [event.clientX - (box?.left ?? 0), event.clientY - (box?.top ?? 0)];
    const key = keyAt(event);
    if (key !== hover) onHover(key);
    placeTip(...pointer.current);
  };
  const [inside, setInside] = useState(false);
  const onClick = (event: MouseEvent) => {
    if ((event.target as Element).closest('.explorer-center') !== null) return;
    // Un clic durante el cambio lo termina, y sigue con lo suyo (REQ-016).
    finish.current?.();
    onSelect(keyAt(event));
  };
  const onDoubleClick = (event: MouseEvent) => {
    const key = keyAt(event);
    const entry = key === null ? undefined : index.get(key);
    if (key !== null && entry !== undefined && canEnter(entry.datum)) onEnter(key);
  };

  // Lo señalado cambia de relleno y lo que ni lo contiene ni está dentro se atenúa (REQ-015).
  const pointed = hover === null || before !== null ? undefined : index.get(hover);
  useEffect(() => {
    const root = svg.current;
    if (root === null || pointed === undefined) return undefined;
    const marked = root.querySelectorAll<SVGElement>('.explorer-now :is([data-piece], [data-for])');
    for (const el of marked) {
      const entry = index.get(el.dataset.piece ?? el.dataset.for ?? '');
      if (entry === pointed) el.setAttribute('data-hover', 'true');
      else if (entry !== undefined && !within(entry, pointed) && !within(pointed, entry)) {
        el.setAttribute('data-off', 'true');
      }
    }
    const timer = window.setTimeout(() => root.setAttribute('data-dimming', 'true'), DIM_DELAY_MS);
    return () => {
      window.clearTimeout(timer);
      for (const el of marked) {
        el.removeAttribute('data-hover');
        el.removeAttribute('data-off');
      }
    };
  }, [pointed, index, drawn]);
  // Entre una pieza y la de al lado la atenuación se mantiene; se quita al no señalar ninguna.
  useEffect(() => {
    if (pointed === undefined) svg.current?.removeAttribute('data-dimming');
  }, [pointed]);

  const labelled = useMemo(
    () => ({
      name: (entry: Entry) => nameOf(entry.datum, t),
      aria: (entry: Entry) => {
        const d = entry.datum;
        const base = t('explorer.blockLabel', {
          name: nameOf(d, t),
          size: bytes(d.bytes),
          percent: number(shareOf(entry)),
          category: t(CATEGORY_LABEL[d.category]),
        });
        const marked = d.protectedZone ? `${base}. ${t('explorer.protected')}` : base;
        return d.excluded ? `${marked}. ${t('explorer.excluded')}` : marked;
      },
    }),
    [t, bytes, number],
  );

  const hatches = (entry: Entry): string[] => {
    const d = entry.datum;
    const out: string[] = [];
    if (colorPatterns && CATEGORY_PATTERN[d.category] !== undefined) out.push(`cat-${d.category}`);
    if (d.isOthers) out.push('small');
    if (d.protectedZone) out.push('protected');
    return out;
  };
  const overlays = (key: string, entry: Entry, path: string) =>
    hatches(entry).map((hatch) => (
      <path
        key={`${key}-${hatch}`}
        data-piece={key}
        d={path}
        fill={`url(#${id}-${hatch})`}
        className="explorer-overlay"
        aria-hidden="true"
      />
    ));

  /** The piece the tour points at: the biggest folder of this level that can be entered. */
  const biggest = useMemo(() => {
    let found: Entry | undefined;
    for (const key of pieces.keys()) {
      const entry = index.get(key);
      if (entry === undefined || entry.depth !== 1 || !canEnter(entry.datum)) continue;
      if (found === undefined || entry.datum.bytes > found.datum.bytes) found = entry;
    }
    return found?.datum.key;
  }, [pieces, index]);

  const now = useMemo(
    () =>
      Array.from(pieces, ([key, geo]) => {
        const entry = index.get(key);
        if (entry === undefined) return null;
        const d = entry.datum;
        const path = piecePath(mode, geo, radii);
        return (
          <g key={key}>
            <path
              d={path}
              className="explorer-block"
              style={tintStyle(entry.tint)}
              data-key={key}
              data-piece={key}
              data-tour={key === biggest ? 'map-block' : undefined}
              data-category={d.category}
              data-others={d.isOthers ? 'true' : undefined}
              data-protected={d.protectedZone ? 'true' : undefined}
              data-excluded={d.excluded ? 'true' : undefined}
              data-enter={canEnter(d) ? 'true' : undefined}
              role="button"
              tabIndex={key === tabStop ? 0 : -1}
              aria-label={labelled.aria(entry)}
              aria-pressed={key === selected}
            />
            {overlays(key, entry, path)}
          </g>
        );
      }),
    // `overlays` solo depende de `colorPatterns` y de `id`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [pieces, index, mode, radii, tabStop, selected, labelled, colorPatterns, biggest],
  );

  const labels = useMemo(
    () =>
      Array.from(pieces, ([key, geo]) => {
        const entry = index.get(key);
        if (entry === undefined) return null;
        return (
          <PieceLabel
            key={key}
            id={`${id}-${key}`}
            entry={entry}
            geo={geo}
            mode={mode}
            radii={radii}
            name={labelled.name(entry)}
            size={bytes(entry.datum.bytes)}
          />
        );
      }),
    // `fonts`: al cargar la letra se miden otra vez.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [pieces, index, mode, radii, labelled, bytes, id, fonts],
  );

  const outline = (key: string | null) => {
    const geo = key === null || before !== null ? undefined : pieces.get(key);
    return geo === undefined ? null : piecePath(mode, geo, radii);
  };
  const chosen = outline(selected);
  const focused = ring ? outline(focusKey) : null;

  // La etiqueta acompaña al puntero; con el teclado, sale sobre la pieza que tiene el foco.
  const told =
    (inside ? pointed : undefined) ?? (focused === null ? undefined : index.get(focusKey!));
  useLayoutEffect(() => {
    if (told === undefined) return;
    const geo = inside && pointed !== undefined ? undefined : pieces.get(told.datum.key);
    if (geo === undefined) {
      placeTip(...pointer.current);
      return;
    }
    const [x, y] = pieceCenter(mode, geo, radii);
    const shift = mode === 'sunburst' ? [stage.width / 2, stage.height / 2] : [0, 0];
    placeTip(x + (shift[0] ?? 0), y + (shift[1] ?? 0));
  });
  const center = pointed ?? (focused === null ? undefined : index.get(focusKey!));
  const centerDatum = center?.datum ?? datum;

  return (
    <div
      className="explorer-frame"
      ref={frame}
      role="presentation"
      onKeyDown={onKeyDown}
      onPointerEnter={() => setInside(true)}
      onPointerMove={onPointerMove}
      onPointerLeave={() => {
        setInside(false);
        onHover(null);
      }}
      onClick={onClick}
      onDoubleClick={onDoubleClick}
      onFocus={(event) => {
        const key = keyAt(event);
        if (key === null) return;
        setFocusKey(key);
        setRing(keyboard.current);
      }}
      onBlur={() => setRing(false)}
    >
      <svg
        ref={svg}
        className="explorer-svg"
        data-mode={mode}
        role="group"
        aria-label={t('explorer.chartLabel', { size: bytes(datum.bytes) })}
        viewBox={
          mode === 'sunburst'
            ? `${-stage.width / 2} ${-stage.height / 2} ${stage.width} ${stage.height}`
            : `0 0 ${stage.width} ${stage.height}`
        }
      >
        <defs>
          <Hatch id={`${id}-protected`} rotate={135} />
          <Hatch id={`${id}-small`} rotate={45} soft />
          {colorPatterns &&
            Object.entries(CATEGORY_PATTERN).map(([category, spec]) => (
              <pattern
                key={category}
                id={`${id}-cat-${category}`}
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
                  <path
                    d={`M0,0V${spec.size}${spec.kind === 'cross' ? `M0,0H${spec.size}` : ''}`}
                    className="explorer-pattern-line"
                    data-thick={spec.thick}
                  />
                )}
              </pattern>
            ))}
        </defs>
        {before !== null && (
          <g className="explorer-before" aria-hidden="true">
            {Array.from(before.scene.pieces, ([key, geo]) => {
              const entry = before.index.get(key);
              if (entry === undefined) return null;
              const path = piecePath(mode, geo, radii);
              return (
                <g key={key}>
                  <path
                    d={path}
                    className="explorer-ghost"
                    data-piece={key}
                    style={tintStyle(entry.tint)}
                  />
                  {overlays(key, entry, path)}
                </g>
              );
            })}
          </g>
        )}
        <g className="explorer-now">
          {now}
          <g className="explorer-labels" aria-hidden="true">
            {labels}
          </g>
        </g>
        <g className="explorer-marks" aria-hidden="true">
          {chosen !== null && <path d={chosen} className="explorer-chosen" />}
          {focused !== null && <path d={focused} className="explorer-focus-halo" />}
          {focused !== null && <path d={focused} className="explorer-focus" />}
        </g>
      </svg>
      {mode === 'sunburst' && (
        <button
          type="button"
          className="explorer-center"
          style={{ inlineSize: 2 * radiusAt(radii, 0) - 8, blockSize: 2 * radiusAt(radii, 0) - 8 }}
          disabled={upName === null}
          onClick={onUp}
        >
          {upName !== null && center === undefined && (
            <svg viewBox="0 0 12 12" aria-hidden="true">
              <path d="M6 10V2M2.5 5.5 6 2l3.5 3.5" />
            </svg>
          )}
          <span className="explorer-center-size">{bytes(centerDatum.bytes)}</span>{' '}
          <span className="explorer-center-name">{nameOf(centerDatum, t)}</span>{' '}
          {center !== undefined && (
            <span className="explorer-center-share">{`${number(shareOf(center), 1)} %`}</span>
          )}
          {/* El nombre del botón lleva lo que se ve y, detrás, lo que hace. */}
          {upName !== null && (
            <span className="visually-hidden">
              {` · ${t('explorer.upTo', { name: untrustedLabel(upName) })}`}
            </span>
          )}
        </button>
      )}
      {told !== undefined && (
        <div className="explorer-tip" ref={tip} aria-hidden="true">
          <b>{fit(nameOf(told.datum, t), 260)}</b>
          <span>
            {t('explorer.tip', {
              size: bytes(told.datum.bytes),
              percent: number(shareOf(told), 1),
              name: untrustedLabel(told.parent?.datum.name ?? ''),
            })}
          </span>
          {told.datum.isOthers && told.datum.count > 0 && (
            <span>
              {t('explorer.average', { size: bytes(told.datum.bytes / told.datum.count) })}
            </span>
          )}
          {told.datum.protectedZone && <span>{t('explorer.protected')}</span>}
        </div>
      )}
    </div>
  );
}

function Hatch({ id, rotate, soft = false }: { id: string; rotate: number; soft?: boolean }) {
  return (
    <pattern
      id={id}
      width="8"
      height="8"
      patternUnits="userSpaceOnUse"
      patternTransform={`rotate(${rotate})`}
    >
      <path d="M0 0V8" className="explorer-hatch" data-soft={soft ? 'true' : undefined} />
    </pattern>
  );
}

/** Nombre y tamaño de una pieza, o el candado de una protegida donde no caben. */
function PieceLabel({
  id,
  entry,
  geo,
  mode,
  radii,
  name,
  size,
}: {
  id: string;
  entry: Entry;
  geo: Geo;
  mode: Mode;
  radii: Radii;
  name: string;
  size: string;
}) {
  const { datum, depth, tint } = entry;
  const header = depth === 1 && datum.kids.length > 0;
  const lines = datum.isOthers
    ? []
    : mode === 'sunburst'
      ? arcLabel(geo, radii, name, size)
      : tileLabel(geo, header, name, size);
  if (lines.length === 0) {
    const room =
      mode === 'sunburst'
        ? (geo[1] - geo[0]) * radiusAt(radii, geo[2] + 0.5)
        : Math.min(geo[2], geo[3]);
    if (!datum.protectedZone || room < LOCK_MIN) return null;
    return <Lock at={pieceCenter(mode, geo, radii)} dataFor={datum.key} tint={tint} />;
  }
  // En un bloque alto del mosaico caben los dos: el nombre arriba y el candado abajo.
  const both = datum.protectedZone && mode === 'treemap' && !header && geo[3] >= TILE_LOCK_MIN;
  return (
    <g className="explorer-label" data-for={datum.key} style={tintStyle(tint)}>
      {lines.map(({ text, kind, path, x, y, end }) =>
        path === undefined ? (
          <text key={kind} x={x} y={y} textAnchor={end ? 'end' : undefined} data-kind={kind}>
            {text}
          </text>
        ) : (
          <g key={kind}>
            <path id={`${id}-${kind}`} d={path} fill="none" />
            <text textAnchor="middle" data-kind={kind}>
              <textPath href={`#${id}-${kind}`} startOffset="50%">
                {text}
              </textPath>
            </text>
          </g>
        ),
      )}
      {both && <Lock at={[geo[0] + 15, geo[1] + geo[3] - 14]} tint={tint} />}
    </g>
  );
}

function Lock({
  at: [x, y],
  dataFor,
  tint,
}: {
  at: [number, number];
  dataFor?: string;
  tint: Tint | null;
}) {
  return (
    <g
      className="explorer-lock"
      data-for={dataFor}
      style={tintStyle(tint)}
      transform={`translate(${(x - 7).toFixed(1)} ${(y - 7).toFixed(1)})`}
    >
      <rect x="2" y="6.5" width="10" height="7" />
      <path d="M4.5 6.5V4.5a2.5 2.5 0 0 1 5 0v2" fill="none" />
    </g>
  );
}
