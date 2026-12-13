// Orden de la tabla de candidatos por columna (REQ-104): tamaño, riesgo o «se regenera».
import type { CandidateDto, Risk } from '../../ipc/types';

export type SortKey = 'size' | 'risk' | 'regen';

/**
 * `desc`: primero lo más grande, lo de más riesgo o lo que sí se regenera; `asc`, al revés. Es el
 * sentido de `aria-sort` de la cabecera.
 */
export type SortDir = 'desc' | 'asc';

/** Columna y sentido elegidos; `null` es el orden en que llegan las filas (el de la barra en el Resumen). */
export type SortState = { key: SortKey; dir: SortDir } | null;

/** Niveles de riesgo de menos a más; una fila protegida va por encima de «peligroso». */
const RISK_RANK: Record<Risk, number> = { seguro: 0, revisar: 1, peligroso: 2 };
const PROTECTED_RANK = 3;

const VALUE: Record<SortKey, (c: CandidateDto) => number> = {
  size: (c) => c.freeable_bytes,
  risk: (c) => (c.protected ? PROTECTED_RANK : RISK_RANK[c.risk]),
  regen: (c) => (c.regenerates ? 1 : 0),
};

/**
 * Las filas en el orden pedido. El orden es estable: dentro de un mismo grupo (mismo riesgo, mismo
 * «se regenera» o mismo tamaño) las filas siguen en el orden en que llegaron.
 */
export function sortCandidates(items: readonly CandidateDto[], sort: SortState): CandidateDto[] {
  if (sort === null) return [...items];
  const value = VALUE[sort.key];
  const sign = sort.dir === 'desc' ? -1 : 1;
  return [...items].sort((a, b) => sign * (value(a) - value(b)));
}

/** Clic en la cabecera `key`: primero `desc`, luego `asc` y, al tercero, vuelta al orden de partida. */
export function nextSort(current: SortState, key: SortKey): SortState {
  if (current === null || current.key !== key) return { key, dir: 'desc' };
  return current.dir === 'desc' ? { key, dir: 'asc' } : null;
}
