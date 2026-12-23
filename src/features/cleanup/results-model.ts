// Resultado de una limpieza, por filas (REQ-009 a REQ-011).
import type { CandidateDto, CleanItemDto } from '../../ipc/types';
import { isInRecycleBin, resultKind } from './cleanup-model';
import type { PlanRun } from './session';

/**
 * `failed`: algo de la fila sigue en su sitio y no se paró por «Detener». `waiting`: no llegó a
 * empezar. `part`: se paró con carpetas por empezar. `done`: se limpió entera.
 */
export type RowState = 'done' | 'part' | 'failed' | 'waiting';

export interface ResultRow {
  ruleId: string;
  items: readonly CleanItemDto[];
  head: CandidateDto | undefined;
  state: RowState;
  /** Lo que salió de su sitio; en una fila fallida o sin empezar, lo que se quería limpiar. */
  bytes: number;
  /** La cifra es un máximo: lo que sobraba lo decidió una herramienta. */
  upTo: boolean;
  /** Carpetas que no llegaron a empezar. */
  left: number;
}

function isFailed(item: CleanItemDto): boolean {
  switch (resultKind(item.result)) {
    case 'failed':
    case 'skipped':
    case 'notRun':
    case 'notRecycled':
    case 'partiallyFreed':
    case 'other':
      return true;
    case 'contentsRecycled':
      return (item.contents_failed ?? 0) > 0;
    default:
      return false;
  }
}

/** De una carpeta con algo en uso, lo demás sí fue a la Papelera. */
export function wentInPart(item: CleanItemDto): boolean {
  return resultKind(item.result) === 'contentsRecycled' && (item.contents_recycled ?? 0) > 0;
}

/** Lo que se quedó a propósito en una limpieza que salió bien: reciente, protegido o de la nube. */
export function keptOnPurpose(items: readonly CleanItemDto[]): number {
  return items.reduce((sum, item) => sum + (isFailed(item) ? 0 : (item.contents_kept ?? 0)), 0);
}

/** Por debajo, lo que cambia el disco mientras corre es ruido de otros programas. */
export const STOPPED_FREED_MIN = 1024 * 1024;

/** Lo que una herramienta ya había liberado cuando la persona la paró (0.4.2), o `null`. */
export function freedBeforeStop(item: CleanItemDto): number | null {
  return item.result === 'command_not_run:cancelled' && (item.disk_freed ?? 0) >= STOPPED_FREED_MIN
    ? item.disk_freed!
    : null;
}

export interface RunResult {
  rows: readonly ResultRow[];
  /** Limpiadas, enteras o hasta donde se llegó. */
  done: readonly ResultRow[];
  failed: readonly ResultRow[];
  waiting: readonly ResultRow[];
  /** Bytes en la Papelera por esta limpieza. */
  bin: number;
  /** Candidatos que se pueden volver a intentar. */
  retry: readonly number[];
}

/** Ya ejecutada: una herramienta o un borrado definitivo con su cifra medida en el disco. */
function measured(item: CleanItemDto): boolean {
  const kind = resultKind(item.result);
  return (
    item.disk_freed !== undefined &&
    item.action !== 'recycle' &&
    (kind === 'commandRan' || kind === 'freed' || kind === 'partiallyFreed')
  );
}

/** De una carpeta limpiada por dentro, lo que salió esta vez: puede ser un segundo intento. */
function sizeOf(item: CleanItemDto): number {
  // 0.4.1: después de limpiar vale la cifra exacta, no la estimación previa.
  if (measured(item)) return item.disk_freed!;
  return (item.contents_failed ?? 0) === 0
    ? (item.contents_bytes ?? item.size_on_disk)
    : item.size_on_disk;
}

export function resultOf(run: PlanRun): RunResult {
  const { preview, candidates } = run.plan;
  const items = run.report?.items ?? [];
  const candidateOf = new Map((preview?.items ?? []).map((i) => [i.id, i.candidate_id]));
  const byId = new Map(candidates.map((c) => [c.id, c]));
  const groups = new Map<string, CleanItemDto[]>();
  for (const item of items) {
    const own = groups.get(item.rule_id);
    if (own === undefined) groups.set(item.rule_id, [item]);
    else own.push(item);
  }
  const rows: ResultRow[] = [...groups].map(([ruleId, own]) => {
    const begun = own.filter((i) => resultKind(i.result) !== 'notStarted');
    const left = own.length - begun.length;
    let state: RowState = 'done';
    if (own.some(isFailed)) state = 'failed';
    else if (begun.length === 0) state = 'waiting';
    else if (left > 0) state = 'part';
    return {
      ruleId,
      items: own,
      head: byId.get(candidateOf.get(own[0]!.id) ?? -1),
      state,
      bytes: (state === 'part' ? begun : own).reduce((sum, i) => sum + sizeOf(i), 0),
      // «hasta» solo si una herramienta terminó y no se pudo medir lo que liberó.
      upTo: own.some((i) => i.action === 'command' && !measured(i) && !isFailed(i)),
      left,
    };
  });
  rows.sort((a, b) => b.bytes - a.bytes);
  const of = (state: RowState) => rows.filter((row) => row.state === state);
  return {
    rows,
    done: rows.filter((row) => row.state === 'done' || row.state === 'part'),
    failed: of('failed'),
    waiting: of('waiting'),
    bin: run.report?.moved_to_recycle_bin_bytes ?? 0,
    retry: items.filter(isFailed).flatMap((i) => candidateOf.get(i.id) ?? []),
  };
}

export { isFailed, isInRecycleBin };
