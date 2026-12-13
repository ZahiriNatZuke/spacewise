import { hierarchy, partition, treemap, treemapSquarify } from 'd3-hierarchy';
import type { HierarchyNode } from 'd3-hierarchy';

import type { Category, NodeView } from '../../ipc/types';

export type SizeMode = 'disk' | 'logical';

/** Niveles que se dibujan bajo la raíz visible (design/dataviz.md §4). */
export const VISIBLE_DEPTH = 3;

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
  kids: Datum[];
}

function sizeOf(node: { logical: number; on_disk: number }, mode: SizeMode): number {
  return mode === 'disk' ? node.on_disk : node.logical;
}

/** Convierte el árbol del IPC en datos de vista, recortado a `depth` niveles bajo `view`. */
export function buildDatum(
  view: NodeView,
  mode: SizeMode,
  isProtected: (node: NodeView) => boolean,
  depth: number = VISIBLE_DEPTH,
): Datum {
  const bytes = sizeOf(view, mode);
  const kids: Datum[] = [];
  let covered = 0;
  if (depth > 0) {
    for (const child of view.children ?? []) {
      const datum = buildDatum(child, mode, isProtected, depth - 1);
      kids.push(datum);
      covered += datum.bytes;
    }
    if (view.others !== undefined) {
      const others = sizeOf(view.others, mode);
      covered += others;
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
  return {
    key: `n${view.id}`,
    node: view,
    name: view.name,
    category: view.category,
    bytes,
    own: kids.length === 0 ? bytes : Math.max(0, bytes - covered),
    count: 0,
    isOthers: false,
    protectedZone: isProtected(view),
    excluded: view.excluded === true,
    kids,
  };
}

function toHierarchy(root: Datum): HierarchyNode<Datum> {
  const tree = hierarchy(root, (d) => (d.kids.length > 0 ? d.kids : null)).sum((d) => d.own);
  // Un disco vacío no tiene área que repartir: se dibuja con valores iguales en vez de NaN.
  return (tree.value ?? 0) > 0 ? tree : tree.sum((d) => (d.kids.length === 0 ? 1 : 0));
}

export const CENTER_RADIUS = 56;
export const RING = 28;
/** Lado del dibujo con escala 1. */
export const SUNBURST_SIZE = 2 * (CENTER_RADIUS + VISIBLE_DEPTH * RING) + 8;
const FULL = Math.PI * 2;

export interface Arc {
  item: HierarchyNode<Datum>;
  key: string;
  path: string;
  /** Longitud del arco en el radio medio, en píxeles. */
  length: number;
  /** Centro del arco, para dibujar el candado. */
  cx: number;
  cy: number;
}

function point(radius: number, angle: number): [number, number] {
  return [radius * Math.sin(angle), -radius * Math.cos(angle)];
}

export function arcPath(a0: number, a1: number, inner: number, outer: number): string {
  const end = Math.min(a1, a0 + FULL - 0.0001);
  const large = end - a0 > Math.PI ? 1 : 0;
  const [x0, y0] = point(outer, a0);
  const [x1, y1] = point(outer, end);
  const [x2, y2] = point(inner, end);
  const [x3, y3] = point(inner, a0);
  return (
    `M${x0.toFixed(2)},${y0.toFixed(2)}A${outer},${outer} 0 ${large} 1 ${x1.toFixed(2)},${y1.toFixed(2)}` +
    `L${x2.toFixed(2)},${y2.toFixed(2)}A${inner},${inner} 0 ${large} 0 ${x3.toFixed(2)},${y3.toFixed(2)}Z`
  );
}

/**
 * Anillos: un arco por nodo bajo la raíz, sin la raíz (que va al centro). `scale` agranda los radios
 * hasta el tamaño real del escenario: si se ampliara el dibujo, crecerían también bordes y letras.
 */
export function sunburstLayout(
  root: Datum,
  scale = 1,
): { root: HierarchyNode<Datum>; arcs: Arc[] } {
  const tree = toHierarchy(root);
  partition<Datum>().size([FULL, 1])(tree);
  const arcs: Arc[] = [];
  for (const item of tree.descendants()) {
    if (item.depth === 0 || item.depth > VISIBLE_DEPTH) continue;
    const { x0, x1 } = item as unknown as { x0: number; x1: number };
    if (x1 - x0 <= 0) continue;
    const inner = (CENTER_RADIUS + (item.depth - 1) * RING) * scale;
    const outer = inner + RING * scale;
    const mid = (inner + outer) / 2;
    const [cx, cy] = point(mid, (x0 + x1) / 2);
    arcs.push({
      item,
      key: item.data.key,
      path: arcPath(x0, x1, inner, outer),
      length: (x1 - x0) * mid,
      cx,
      cy,
    });
  }
  return { root: tree, arcs };
}

/** Tamaño de reserva (sin medida del escenario, p. ej. en pruebas). */
export const TREEMAP_WIDTH = 640;
export const TREEMAP_HEIGHT = 400;

/** Franja de rótulo (nombre y tamaño) de un bloque de primer nivel con contenido. */
export const TILE_HEADER = 26;
/** El mosaico dibuja dos niveles (bloque y subcarpetas), como la maqueta. */
export const TREEMAP_DEPTH = 2;

export interface Tile {
  item: HierarchyNode<Datum>;
  key: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Mosaico anidado: un rectángulo por nodo bajo la raíz; los padres se dibujan antes que sus hijos. */
export function treemapLayout(
  root: Datum,
  width: number = TREEMAP_WIDTH,
  height: number = TREEMAP_HEIGHT,
): { root: HierarchyNode<Datum>; tiles: Tile[] } {
  const tree = toHierarchy(root);
  // Cada bloque con contenido reserva arriba su franja de rótulo, como en la maqueta.
  const header = (node: HierarchyNode<Datum>) => (node.depth === 1 ? TILE_HEADER : 0);
  treemap<Datum>()
    .size([width, height])
    .tile(treemapSquarify)
    .paddingInner(1)
    .paddingOuter(0)
    .paddingTop(header)(tree);
  const tiles: Tile[] = [];
  for (const item of tree.descendants()) {
    if (item.depth === 0) continue;
    const { x0, y0, x1, y1 } = item as unknown as {
      x0: number;
      y0: number;
      x1: number;
      y1: number;
    };
    if (x1 - x0 <= 0 || y1 - y0 <= 0) continue;
    tiles.push({ item, key: item.data.key, x: x0, y: y0, width: x1 - x0, height: y1 - y0 });
  }
  return { root: tree, tiles };
}

/** ¿Se puede entrar en este bloque? Un directorio con hijos o con más contenido; nunca «otros». */
export function canEnter(datum: Datum): boolean {
  const node = datum.node;
  if (datum.isOthers || node === null || node.kind !== 'dir') return false;
  return (node.children?.length ?? 0) > 0 || node.more === true || node.others !== undefined;
}
