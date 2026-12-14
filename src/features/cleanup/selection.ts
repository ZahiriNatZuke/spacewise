// La lista de limpieza y lo marcado en ella: una fila por regla y modo de limpiar (REQ-003), en
// cinco grupos (REQ-002), con cifras que cuentan cada archivo una sola vez (REQ-031).
import type { CandidateDto } from '../../ipc/types';
import { isExecutable } from './cleanup-model';

/**
 * - `recreate`: se vuelve a crear solo.
 * - `look`: hay que mirarlo antes, porque no vuelve.
 * - `admin`: se limpia con permisos de administrador, aparte.
 * - `manual`: lo tiene que hacer la persona, con una guía.
 * - `info`: solo se informa (red, extraíble sin Papelera, riesgo alto, zona protegida).
 */
export type RowGroup = 'recreate' | 'look' | 'admin' | 'manual' | 'info';

export interface CleanupRow {
  /** Regla y grupo: identifica la fila mientras dura la lista. */
  key: string;
  group: RowGroup;
  /** Carpetas de la fila, de mayor a menor. */
  items: readonly CandidateDto[];
  /** La carpeta más grande, de la que salen el nombre y los textos de la regla. */
  head: CandidateDto;
  bytes: number;
  /** La cifra es un máximo: lo que sobra lo decide una herramienta. */
  upTo: boolean;
}

export function groupOf(c: CandidateDto, elevationOn: boolean): RowGroup {
  if (c.protected) return 'info';
  switch (c.actionability.kind) {
    case 'executable':
      return c.regenerates ? 'recreate' : 'look';
    case 'elevated':
      return elevationOn ? 'admin' : 'manual';
    case 'guide':
      return 'manual';
    case 'informative':
      return c.actionability.reason === 'requires_admin' ? 'manual' : 'info';
  }
}

/** Cifras de los candidatos de un análisis, sin contar dos veces lo que está dentro de otro. */
export class Sizes {
  readonly #byId: ReadonlyMap<number, CandidateDto>;
  readonly #cleaned: ReadonlyMap<number, number>;

  constructor(all: readonly CandidateDto[], cleaned: readonly number[] = []) {
    this.#byId = new Map(all.map((c) => [c.id, c]));
    // Lo ya limpiado se descuenta de lo que lo contiene: esa carpeta sigue en la lista.
    const gone = new Set(cleaned);
    const minus = new Map<number, number>();
    for (const id of gone) {
      const c = this.#byId.get(id);
      if (c === undefined) continue;
      for (const outer of this.#outers(c)) {
        if (gone.has(outer)) break;
        minus.set(outer, (minus.get(outer) ?? 0) + c.freeable_bytes);
      }
    }
    this.#cleaned = minus;
  }

  /** Candidatos que contienen a `c`, del más cercano al más lejano. */
  #outers(c: CandidateDto): number[] {
    const out: number[] = [];
    for (let at = c.nested_in; at !== undefined; at = this.#byId.get(at)?.nested_in) {
      // Un dato mal formado no puede dejar la pantalla dando vueltas.
      if (out.includes(at)) break;
      out.push(at);
    }
    return out;
  }

  of(c: CandidateDto): number {
    return Math.max(0, c.freeable_bytes - (this.#cleaned.get(c.id) ?? 0));
  }

  /** Suma de varios: lo que está dentro de otro de la lista ya va en su cifra. */
  total(list: readonly CandidateDto[]): number {
    const ids = new Set(list.map((c) => c.id));
    return list
      .filter((c) => !this.#outers(c).some((id) => ids.has(id)))
      .reduce((sum, c) => sum + this.of(c), 0);
  }
}

/** Lo que aún se ofrece: ni lo ya limpiado ni lo que no libera nada. */
export function offered(
  all: readonly CandidateDto[],
  cleaned: readonly number[],
  sizes: Sizes,
): CandidateDto[] {
  const gone = new Set(cleaned);
  return all.filter((c) => !gone.has(c.id) && sizes.of(c) > 0);
}

export function rowsOf(
  items: readonly CandidateDto[],
  elevationOn: boolean,
  sizes: Sizes,
): CleanupRow[] {
  const byKey = new Map<string, { group: RowGroup; items: CandidateDto[] }>();
  for (const c of items) {
    const group = groupOf(c, elevationOn);
    const key = `${group}:${c.rule_id}`;
    const row = byKey.get(key);
    if (row === undefined) byKey.set(key, { group, items: [c] });
    else row.items.push(c);
  }
  return [...byKey]
    .map(([key, { group, items: own }]) => {
      const sorted = [...own].sort((a, b) => sizes.of(b) - sizes.of(a));
      return {
        key,
        group,
        items: sorted,
        head: sorted[0]!,
        bytes: sizes.total(own),
        upTo: own.some((c) => c.method === 'command'),
      };
    })
    .sort((a, b) => b.bytes - a.bytes);
}

/** Con casilla: lo que limpia la app, sola o con permisos de administrador. */
export function isSelectable(c: CandidateDto, elevationOn: boolean): boolean {
  return !c.protected && (isExecutable(c) || (elevationOn && c.actionability.kind === 'elevated'));
}

/**
 * Lo marcado. Mientras la persona no toca nada vale la preselección: solo lo seguro (`preselected`).
 * Lo añadido desde Explorar se suma siempre.
 */
export function selectedIds(
  picked: readonly number[] | null,
  queued: readonly number[],
  items: readonly CandidateDto[],
  elevationOn: boolean,
): Set<number> {
  const base =
    picked ??
    items.filter((c) => isExecutable(c) && c.preselected && c.risk === 'seguro').map((c) => c.id);
  const wanted = new Set([...base, ...queued]);
  const chosen = items.filter((c) => wanted.has(c.id) && isSelectable(c, elevationOn));
  // Con permisos de administrador se limpia la regla entera: no hay media fila.
  const whole = new Set(chosen.filter((c) => !isExecutable(c)).map((c) => c.rule_id));
  return new Set(
    items
      .filter((c) => isSelectable(c, elevationOn))
      .filter((c) => (isExecutable(c) ? wanted.has(c.id) : whole.has(c.rule_id)))
      .map((c) => c.id),
  );
}
