// Lógica pura del resumen de una unidad: segmentos de la barra y umbral de «Otros» (REQ-011, REQ-014).
import type { SizeMode } from '../../app/state';
import type {
  CandidateDto,
  Category,
  CategoryBytes,
  DriveDto,
  NodeView,
  SavedScanDto,
} from '../../ipc/types';

const MIB = 1024 * 1024;
export const OTHERS_FRACTION_PPM = 10_000; // 1 % de la capacidad
export const OTHERS_MIN_BYTES = 64 * MIB;

/** Categorías con color, en el orden fijo de los slots (design/dataviz.md §1). */
export const COLOR_CATEGORIES = [
  'games',
  'apps',
  'system',
  'dev',
  'other',
  'cache',
  'personal',
  'cloud',
] as const satisfies readonly Category[];

export type SegmentKey = (typeof COLOR_CATEGORIES)[number] | 'unaccounted' | 'free';
export const SEGMENT_ORDER: readonly SegmentKey[] = [...COLOR_CATEGORIES, 'unaccounted', 'free'];

/**
 * Umbral relativo de «Otros»: lo que pesa menos de `max(1 % de la capacidad, 64 MiB)` se suma a la
 * categoría «Otros» en vez de salir con la suya (decisión del 2026-12-02; mismo valor que
 * `PruneConfig` en el backend).
 */
export function othersThreshold(capacityBytes: number): number {
  return Math.max(Math.floor((capacityBytes * OTHERS_FRACTION_PPM) / 1_000_000), OTHERS_MIN_BYTES);
}

export interface Segment {
  key: SegmentKey;
  bytes: number;
  /** Fracción de la capacidad (0 a 1). */
  fraction: number;
}

function sizeOf(node: { logical: number; on_disk: number }, mode: SizeMode): number {
  return mode === 'disk' ? node.on_disk : node.logical;
}

function isColorCategory(category: Category): category is (typeof COLOR_CATEGORIES)[number] {
  return (COLOR_CATEGORIES as readonly string[]).includes(category);
}

/**
 * Barra del resumen. Con `categoryBytes` (la vista de la raíz del análisis) cada archivo cuenta en
 * su propia categoría, como en la barra en vivo del escaneo: una carpeta de primer nivel que mezcla
 * documentos, datos de apps y cachés (`Users`) no se pinta de un solo color. Sin ellos (un backend
 * antiguo) reparte los hijos de la raíz por categoría y manda a «Otros» lo que queda bajo el umbral
 * relativo. En los dos casos cierra la cuenta con «Sistema y no contabilizado» y «Libre» para que
 * todo sume la capacidad.
 *
 * `freed` son los bytes borrados después del análisis, por categoría: se descuentan de la suya. Si
 * aun así lo escaneado no cabe en lo usado (se vació la Papelera, limpió una herramienta), las
 * franjas se estrechan por igual para que la barra nunca pase de la capacidad.
 */
export function buildSegments(
  root: NodeView,
  drive: DriveDto,
  mode: SizeMode,
  categoryBytes?: CategoryBytes,
  freed?: readonly number[],
): Segment[] {
  const threshold = othersThreshold(drive.total_bytes);
  const totals = new Map<SegmentKey, number>();
  const add = (key: SegmentKey, bytes: number) => totals.set(key, (totals.get(key) ?? 0) + bytes);
  let scanned = 0;
  const perCategory = categoryBytes === undefined ? undefined : categoryBytes[sizeKey(mode)];
  if (perCategory !== undefined && perCategory.length === COLOR_CATEGORIES.length) {
    COLOR_CATEGORIES.forEach((key, i) => {
      const bytes = Math.max(0, (perCategory[i] ?? 0) - (freed?.[i] ?? 0));
      scanned += bytes;
      add(key, bytes);
    });
  } else {
    for (const child of root.children ?? []) {
      const bytes = sizeOf(child, mode);
      scanned += bytes;
      add(bytes < threshold || !isColorCategory(child.category) ? 'other' : child.category, bytes);
    }
    if (root.others !== undefined) {
      const bytes = sizeOf(root.others, mode);
      scanned += bytes;
      add('other', bytes);
    }
  }
  const used = Math.max(0, drive.total_bytes - drive.free_bytes);
  add('unaccounted', Math.max(0, used - scanned));
  add('free', drive.free_bytes);
  const capacity = Math.max(drive.total_bytes, 1);
  return SEGMENT_ORDER.map((key) => {
    const bytes = totals.get(key) ?? 0;
    const fit = key !== 'free' && scanned > used ? used / scanned : 1;
    return { key, bytes, fraction: (bytes * fit) / capacity };
  });
}

function sizeKey(mode: SizeMode): keyof CategoryBytes {
  return mode === 'disk' ? 'on_disk' : 'logical';
}

/** Segmento de la barra que le corresponde a un candidato: su categoría, o «Otros» si no tiene color propio. */
export function segmentKeyOf(category: Category | undefined): SegmentKey {
  return category !== undefined && isColorCategory(category) ? category : 'other';
}

/**
 * Orden por defecto de las recomendaciones (REQ-103): por categoría, en el orden de los segmentos de
 * la barra (`SEGMENT_ORDER`), y dentro de cada categoría de mayor a menor espacio recuperable.
 */
export function byBarOrder(items: readonly CandidateDto[]): CandidateDto[] {
  const rank = (c: CandidateDto) => SEGMENT_ORDER.indexOf(segmentKeyOf(c.category));
  return [...items].sort((a, b) => rank(a) - rank(b) || b.freeable_bytes - a.freeable_bytes);
}

/** La barra de un escaneo guardado, con el disco tal como estaba al escanearlo. */
export function savedSegments(
  saved: SavedScanDto,
  drive: DriveDto,
  mode: 'disk' | 'logical',
): Segment[] {
  const root: NodeView = {
    id: 0,
    name: `${saved.letter}:\\`,
    kind: 'dir',
    category: 'other',
    logical: saved.logical_bytes,
    on_disk: saved.allocated_bytes,
    protected: false,
  };
  return buildSegments(
    root,
    { ...drive, total_bytes: saved.total_bytes, free_bytes: saved.free_bytes },
    mode,
    saved.category_bytes,
  );
}
