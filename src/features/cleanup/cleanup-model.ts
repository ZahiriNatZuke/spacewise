import type { MessageKey } from '../../i18n';
import type {
  CandidateDto,
  CleanItemDto,
  CleanReportDto,
  ItemResultRoot,
  OplogRecord,
  PreviewCommandDto,
  PreviewItemDto,
  ReasonDto,
} from '../../ipc/types';

/** El contrato ya trae `guide_text`, `official_action` y `untrusted_after`. */
export type CleanupCandidate = CandidateDto;
export type CleanupResultItem = CleanItemDto;

export function isExecutable(candidate: CandidateDto): boolean {
  return candidate.actionability.kind === 'executable';
}

/**
 * Reglas de cachés de shaders: se regeneran solas, pero la primera vez que se abre cada juego tiene
 * que recompilarlos y puede tardar minutos en cargar. La revisión lo avisa antes de limpiar.
 */
export const SHADER_CACHE_RULES: ReadonlySet<string> = new Set([
  'd3d-shader-cache',
  'nvidia-dxcache',
  'steam-shadercache',
]);

const CLEANED_KINDS: ReadonlySet<ResultKind> = new Set([
  'recycled',
  'contentsRecycled',
  'freed',
  'commandRan',
]);

/**
 * Lo quitado a medias solo cuenta si salió más de lo que quedó. De un borrado parcial el informe no
 * dice cuánto salió: lo decide el registro de operaciones (`get_cleaned_since`).
 */
function isCleaned(item: CleanItemDto): boolean {
  const kind = resultKind(item.result);
  if (kind !== 'contentsRecycled' || item.contents_recycled === undefined)
    return CLEANED_KINDS.has(kind);
  const failed = item.contents_failed ?? 0;
  // Con lo medido decide el tamaño: tres archivos chicos no valen por el grande que quedó.
  if (item.contents_bytes !== undefined)
    return (
      item.contents_recycled > 0 && (failed === 0 || item.contents_bytes * 2 >= item.size_on_disk)
    );
  return item.contents_recycled > failed;
}

/**
 * Candidatos que una limpieza real dejó hechos: alguno de sus elementos acabó en la Papelera, se
 * liberó o pasó por la propia herramienta. Se casan por regla y ruta, no por id, para no depender de
 * qué id lleva cada línea del informe. Un simulacro no limpia nada.
 */
export function cleanedCandidateIds(
  candidates: readonly CandidateDto[],
  report: CleanReportDto,
): number[] {
  if (report.dry_run) return [];
  const done = new Set(
    report.items.filter(isCleaned).map((item) => `${item.rule_id}\u0000${item.path}`),
  );
  return candidates.filter((c) => done.has(`${c.rule_id}\u0000${c.path}`)).map((c) => c.id);
}

/** REQ-023: solo se preseleccionan los `seguro` que se pueden ejecutar. */
export function defaultSelection(items: readonly CandidateDto[]): Set<number> {
  return new Set(
    items.filter((c) => isExecutable(c) && c.preselected && c.risk === 'seguro').map((c) => c.id),
  );
}

/** REQ-050: borrado definitivo solo en `seguro` que se regeneran, sin `command` y con permiso del plan. */
export function permanentOffered(
  item: PreviewItemDto,
  candidate: CandidateDto | undefined,
): boolean {
  return (
    item.permanent_allowed &&
    item.action === 'recycle' &&
    candidate !== undefined &&
    candidate.risk === 'seguro' &&
    candidate.regenerates &&
    candidate.method !== 'command' &&
    candidate.permanent_delete_allowed
  );
}

/**
 * REQ-076: `untrusted` y `not_verified` nunca se ejecutan. `blocked` tampoco: un archivo de
 * configuración pararía la herramienta al lanzarla (0.3.1, REQ-003).
 */
export function isBlocked(command: PreviewCommandDto | undefined): boolean {
  return (
    command?.verification === 'untrusted' ||
    command?.verification === 'not_verified' ||
    command?.verification === 'blocked'
  );
}

export function needsApproval(command: PreviewCommandDto | undefined): boolean {
  return command?.verification === 'unknown';
}

export type ResultKind =
  | 'dryRun'
  | 'recycled'
  | 'contentsRecycled'
  | 'freed'
  | 'partiallyFreed'
  | 'notRecycled'
  | 'skipped'
  | 'failed'
  | 'commandRan'
  | 'notRun'
  | 'notStarted'
  | 'nothing'
  | 'other';

/** Cada token que escribe el motor (`ItemResult::token`); el compilador exige cubrirlos todos. */
const ITEM_RESULT_KINDS: Record<ItemResultRoot, ResultKind> = {
  dry_run: 'dryRun',
  moved_to_recycle_bin: 'recycled',
  contents_moved_to_recycle_bin: 'contentsRecycled',
  freed: 'freed',
  partially_freed: 'partiallyFreed',
  not_recycled: 'notRecycled',
  unverified: 'failed',
  skipped: 'skipped',
  rejected: 'failed',
  failed: 'failed',
  command_ran: 'commandRan',
  command_not_run: 'notRun',
  not_started: 'notStarted',
};

const RESULT_KINDS: Record<string, ResultKind> = {
  ...ITEM_RESULT_KINDS,
  // «Liberar espacio» de la nube (REQ-088): el cliente de sincronización recibió el archivo.
  requested: 'freed',
  // Lo que hizo el ayudante de administrador y el vaciado de la Papelera.
  done: 'freed',
  partial: 'partiallyFreed',
  nothing: 'nothing',
  emptied: 'freed',
};

/** El token estable puede llevar un motivo tras `:` (`skipped:in_use`). */
export function resultKind(token: string): ResultKind {
  // La herramienta se lanzó, pero terminó con error o agotó su tiempo: no se da por limpiado.
  if (token === 'command_ran:error') return 'failed';
  return RESULT_KINDS[token.split(':')[0] ?? ''] ?? 'other';
}

/**
 * El elemento está en la Papelera, entero o con su contenido (la carpeta se queda): lo que cuenta
 * `moved_to_recycle_bin_bytes`. El contrato lo compara con lo que cuenta el motor.
 */
export function isInRecycleBin(token: string): boolean {
  const kind = resultKind(token);
  return kind === 'recycled' || kind === 'contentsRecycled';
}

export const RESULT_LABEL: Record<ResultKind, MessageKey> = {
  dryRun: 'cleanup.result.dryRun',
  recycled: 'cleanup.result.recycled',
  contentsRecycled: 'cleanup.result.contentsRecycled',
  freed: 'cleanup.result.freed',
  partiallyFreed: 'cleanup.result.partiallyFreed',
  notRecycled: 'cleanup.result.notRecycled',
  skipped: 'cleanup.result.skipped',
  failed: 'cleanup.result.failed',
  commandRan: 'cleanup.result.commandRan',
  notRun: 'cleanup.result.notRun',
  notStarted: 'cleanup.result.notStarted',
  nothing: 'cleanup.result.nothing',
  other: 'cleanup.result.other',
};

type Translate = (key: MessageKey, params?: Record<string, string | number>) => string;

/** Motivo de un código del backend, traducido. `other` lleva el texto crudo. */
export function reasonText(t: Translate, r: ReasonDto): string {
  // El resto de códigos existen en es.json y en.json (lo vigila un test de Rust).
  return r.code === 'other'
    ? (r.params.text ?? r.code)
    : t(`cleanup.preview.reasons.${r.code}` as MessageKey, r.params);
}

const MARKER = 'untrusted_after=';

/** Motivo de `untrusted_after` en el detalle de un registro del oplog, o `null`. */
export function untrustedAfterOf(detail: string | null | undefined): string | null {
  if (!detail) return null;
  const at = detail.indexOf(MARKER);
  if (at < 0) return null;
  const why = detail.slice(at + MARKER.length).trim();
  return why === '' || why === 'None' ? null : why;
}

/** Motivo de `untrusted_after` de un elemento del informe, si lo trae. */
export function untrustedAfterOfItem(item: CleanupResultItem): string | null {
  return item.untrusted_after && item.untrusted_after !== '' ? item.untrusted_after : null;
}

export function recordText(record: OplogRecord, ...keys: string[]): string | null {
  for (const key of keys) {
    const value = record[key];
    if (typeof value === 'string' && value !== '') return value;
    if (typeof value === 'number') return String(value);
  }
  return null;
}

/** Solo se pueden copiar si el texto existe. */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
