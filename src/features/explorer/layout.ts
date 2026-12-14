import { hierarchy, partition, treemap, treemapSquarify } from 'd3-hierarchy';
import type { HierarchyNode } from 'd3-hierarchy';

import type { Category, NodeView } from '../../ipc/types';
import { siblingStep, tintOf, type Tint } from './color';

export type SizeMode = 'disk' | 'logical';
export type Mode = 'sunburst' | 'treemap';

/** Niveles que se dibujan en los anillos (design/dataviz.md §4) y que se piden al motor. */
export const VISIBLE_DEPTH = 3;
/** El mosaico dibuja dos: bloque y subcarpetas. */
export const TREEMAP_DEPTH = 2;

/** Un bloque de la vista: un nodo del árbol del IPC o el grupo «otros» de su padre. */
export interface Datum {
  /** Clave estable: `n<id>` para un nodo, `o<id del padre>` para «otros». */
  key: string;
  node: NodeView | null;
  name: string;
  category: Category;
  /** Tamaño del bloque en el modo elegido. */
  bytes: number;
  /** Lo que aporta al área: el resto de la carpeta que ningún hijo detallado cubre. */
  own: number;
  /** Elementos que agrupa «otros»; 0 en un nodo normal. */
  count: number;
  isOthers: boolean;
  protectedZone: boolean;
  /** Ruta excluida por el usuario (REQ-097): se mide, pero nunca se propone limpiarla. */
  excluded: boolean;
  /** De mayor a menor; lo pequeño agrupado, siempre al final. */
  kids: Datum[];
}

function sizeOf(node: { logical: number; on_disk: number }, mode: SizeMode): number {
  return mode === 'disk' ? node.on_disk : node.logical;
}

/** Convierte el árbol del IPC en datos de vista, recortado a `depth` niveles bajo `view`. */
export function buildDatum(view: NodeView, mode: SizeMode, depth: number = VISIBLE_DEPTH): Datum {
  const bytes = sizeOf(view, mode);
  const kids: Datum[] = [];
  if (depth > 0) {
    for (const child of view.children ?? []) kids.push(buildDatum(child, mode, depth - 1));
    kids.sort((a, b) => b.bytes - a.bytes);
    if (view.others !== undefined) {
      const others = sizeOf(view.others, mode);
      kids.push({
        key: `o${view.id}`,
        node: null,
        name: '',
        category: view.category,
        bytes: others,
        own: others,
        count: view.others.count,
        isOthers: true,
        protectedZone: false,
        excluded: false,
        kids: [],
      });
    }
  }
  const covered = kids.reduce((sum, kid) => sum + kid.bytes, 0);
  return {
    key: `n${view.id}`,
    node: view,
    name: view.name,
    category: view.category,
    bytes,
    own: kids.length === 0 ? bytes : Math.max(0, bytes - covered),
    count: 0,
    isOthers: false,
    protectedZone: view.protected,
    excluded: view.excluded === true,
    kids,
  };
}

/** Un bloque con su sitio en la carpeta que se mira. */
export interface Entry {
  datum: Datum;
  parent: Entry | null;
  depth: number;
  tint: Tint | null;
}

/** Todos los bloques de la vista por su clave, con su padre y su color. */
export function buildIndex(root: Datum): Map<string, Entry> {
  const index = new Map<string, Entry>();
  const add = (datum: Datum, parent: Entry | null, depth: number, steps: number) => {
    const entry: Entry = {
      datum,
      parent,
      depth,
      tint: tintOf(datum.category, depth, steps, datum.isOthers),
    };
    index.set(datum.key, entry);
    const places = new Map<Category, number>();
    for (const kid of datum.kids) {
      const place = places.get(kid.category) ?? 0;
      if (!kid.isOthers) places.set(kid.category, place + 1);
      add(kid, entry, depth + 1, steps + (kid.isOthers ? 0 : siblingStep(depth + 1, place)));
    }
  };
  add(root, null, 0, 0);
  return index;
}

/**
 * Sitio de una pieza. En los anillos: ángulo inicial, ángulo final y anillo (0 es el de dentro;
 * admite valores intermedios durante una transición). En el mosaico: x, y, ancho y alto.
 */
export type Geo = readonly [number, number, number, number];
export interface Stage {
  width: number;
  height: number;
}

/** Tamaño de reserva (sin medida del escenario, p. ej. en pruebas). */
export const DEFAULT_STAGE: Stage = { width: 640, height: 400 };
/** Franja de rótulo (nombre y tamaño) de un bloque de primer nivel con contenido. */
export const TILE_HEADER = 26;
const FULL = Math.PI * 2;
/** Borde del centro y de cada anillo, en partes del radio: el de dentro es el más ancho. */
const RINGS = [0.31, 0.565, 0.795, 1] as const;
const MIN_RADIUS = 150;
const EDGE = 6;

function toHierarchy(root: Datum, depth: number): HierarchyNode<Datum> {
  const cut = (datum: Datum, left: number): Datum =>
    left === 0
      ? { ...datum, own: datum.bytes, kids: [] }
      : { ...datum, kids: datum.kids.map((kid) => cut(kid, left - 1)) };
  const tree = hierarchy(cut(root, depth), (d) => (d.kids.length > 0 ? d.kids : null)).sum(
    (d) => d.own,
  );
  // Un disco vacío no tiene área que repartir: se dibuja con valores iguales en vez de NaN.
  return (tree.value ?? 0) > 0 ? tree : tree.sum((d) => (d.kids.length === 0 ? 1 : 0));
}

/** Dónde va cada pieza, por clave; los padres van antes que sus hijos. */
export function layout(root: Datum, mode: Mode, stage: Stage): Map<string, Geo> {
  const places = new Map<string, Geo>();
  if (mode === 'sunburst') {
    const tree = partition<Datum>().size([FULL, 1])(toHierarchy(root, VISIBLE_DEPTH));
    for (const { data, depth, x0, x1 } of tree.descendants()) {
      if (depth > 0 && x1 > x0) places.set(data.key, [x0, x1, depth - 1, 0]);
    }
    return places;
  }
  const tree = treemap<Datum>()
    .size([stage.width, stage.height])
    .tile(treemapSquarify)
    .paddingTop((node) => (node.depth === 1 ? TILE_HEADER : 0))(toHierarchy(root, TREEMAP_DEPTH));
  for (const { data, depth, x0, y0, x1, y1 } of tree.descendants()) {
    if (depth > 0 && x1 > x0 && y1 > y0) places.set(data.key, [x0, y0, x1 - x0, y1 - y0]);
  }
  return places;
}

export type Radii = readonly number[];

/** Los cuatro bordes de los anillos, de dentro a fuera. */
export function ringRadii({ width, height }: Stage): Radii {
  const outer = Math.max(MIN_RADIUS, Math.min(width, height) / 2 - EDGE);
  return RINGS.map((part) => part * outer);
}

/** Radio interior del anillo `ring`; entre dos anillos, el que le toca. */
export function radiusAt(radii: Radii, ring: number): number {
  const at = Math.min(radii.length - 1, Math.max(0, ring));
  const below = Math.min(radii.length - 2, Math.floor(at));
  const from = radii[below] ?? 0;
  return from + ((radii[below + 1] ?? from) - from) * (at - below);
}

export function polar(radius: number, angle: number): string {
  return `${(radius * Math.sin(angle)).toFixed(2)},${(-radius * Math.cos(angle)).toFixed(2)}`;
}

/** Contorno de una pieza; vacío si a ese tamaño no se ve. */
export function piecePath(mode: Mode, geo: Geo, radii: Radii): string {
  if (mode === 'treemap') {
    const [x, y, w, h] = geo.map((v) => v.toFixed(1));
    return geo[2] > 0.2 && geo[3] > 0.2 ? `M${x},${y}h${w}v${h}h-${w}Z` : '';
  }
  const [a, b, ring] = geo;
  const inner = radiusAt(radii, ring);
  const outer = radiusAt(radii, ring + 1);
  if (b - a <= 0.0005 || outer - inner <= 0.5) return '';
  const end = Math.min(b, a + FULL - 0.0001);
  const large = end - a > Math.PI ? 1 : 0;
  const r0 = inner.toFixed(2);
  const r1 = outer.toFixed(2);
  return (
    `M${polar(outer, a)}A${r1},${r1} 0 ${large} 1 ${polar(outer, end)}` +
    `L${polar(inner, end)}A${r0},${r0} 0 ${large} 0 ${polar(inner, a)}Z`
  );
}

/** Centro de una pieza, para la etiqueta que acompaña al foco y para el candado. */
export function pieceCenter(mode: Mode, geo: Geo, radii: Radii): [number, number] {
  if (mode === 'treemap') return [geo[0] + geo[2] / 2, geo[1] + geo[3] / 2];
  const radius = (radiusAt(radii, geo[2]) + radiusAt(radii, geo[2] + 1)) / 2;
  const angle = (geo[0] + geo[1]) / 2;
  return [radius * Math.sin(angle), -radius * Math.cos(angle)];
}

/** ¿Se puede entrar en este bloque? Un directorio con hijos o con más contenido; nunca «otros». */
export function canEnter(datum: Datum): boolean {
  const node = datum.node;
  if (datum.isOthers || node === null || node.kind !== 'dir') return false;
  return (node.children?.length ?? 0) > 0 || node.more === true || node.others !== undefined;
}
