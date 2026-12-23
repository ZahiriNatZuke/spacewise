// Selección de copias de un grupo de duplicados (REQ-096). La regla de dejar al menos una copia
// la impone el backend; aquí solo se evita ofrecer lo que rechazaría.
import type { DuplicateGroupDto, DuplicateSelection } from '../../ipc/types';

/** Como mucho por orden, igual que el backend. */
export const MAX_PER_ORDER = 50;

/** Umbrales de tamaño que se ofrecen, de 64 KiB a 1 GiB (por defecto 1 MiB). */
export const MIN_SIZES: readonly number[] = [
  64 * 1024,
  256 * 1024,
  1024 * 1024,
  10 * 1024 * 1024,
  100 * 1024 * 1024,
  1024 * 1024 * 1024,
];
export const DEFAULT_MIN_SIZE = 1024 * 1024;

/** Copia por su grupo y su posición en la respuesta de `find_duplicates`. */
export type CopyKey = `${number}:${number}`;

export const copyKey = (group: number, copy: number): CopyKey => `${group}:${copy}`;

/**
 * Se puede marcar la copia `copy` del grupo si no está ya en la Papelera, si no es de Datos del
 * usuario sin modo experto y si, marcándola, sigue quedando otra copia que no se va.
 */
export function canPick(
  group: DuplicateGroupDto,
  index: number,
  copy: number,
  picked: ReadonlySet<CopyKey>,
  removed: ReadonlySet<CopyKey>,
  expertOn: boolean,
  /** `groupPicked(...).staying`, so a group is counted once and not once per copy (REQ-042). */
  staying = groupPicked(group, index, picked, removed).staying,
): boolean {
  const key = copyKey(index, copy);
  if (removed.has(key)) return false;
  if (picked.has(key)) return true;
  if (group.copies[copy]?.tier === 'user_data' && !expertOn) return false;
  // This copy is one of those staying: another one has to stay besides it.
  return staying > 1;
}

/** La orden para el backend: grupos y copias por índice, nunca rutas. */
export function selections(picked: ReadonlySet<CopyKey>): DuplicateSelection[] {
  const byGroup = new Map<number, number[]>();
  for (const key of picked) {
    const [group, copy] = key.split(':').map(Number) as [number, number];
    byGroup.set(group, [...(byGroup.get(group) ?? []), copy]);
  }
  return [...byGroup.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([group, copies]) => ({ group, copies: copies.sort((a, b) => a - b) }));
}

/** Bytes en disco de lo marcado. */
export function pickedBytes(groups: readonly DuplicateGroupDto[], picked: ReadonlySet<CopyKey>) {
  let total = 0;
  for (const key of picked) {
    const [group, copy] = key.split(':').map(Number) as [number, number];
    total += groups[group]?.copies[copy]?.on_disk ?? 0;
  }
  return total;
}

/** Nombre de archivo de una ruta de Windows. */
export const fileName = (path: string): string => path.slice(path.lastIndexOf('\\') + 1) || path;

/** Lo marcado de un grupo y cuántas de sus copias se quedan. */
export function groupPicked(
  group: DuplicateGroupDto,
  index: number,
  picked: ReadonlySet<CopyKey>,
  removed: ReadonlySet<CopyKey>,
): { count: number; size: number; staying: number } {
  const out = { count: 0, size: 0, staying: 0 };
  group.copies.forEach((copy, c) => {
    const key = copyKey(index, c);
    if (picked.has(key)) {
      out.count++;
      out.size += copy.on_disk;
    } else if (!removed.has(key)) out.staying++;
  });
  return out;
}
