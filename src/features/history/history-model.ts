// Lógica pura del Historial: convierte los registros crudos del registro de operaciones en
// entradas legibles (una por regla y tanda de limpieza) con sus elementos.
import type { MessageKey } from '../../i18n';
import type { OplogRecord, OplogRun } from '../../ipc/types';
import {
  recordText,
  resultKind,
  untrustedAfterOf,
  type ResultKind,
} from '../cleanup/cleanup-model';
import { STOPPED_FREED_MIN } from '../cleanup/results-model';

/** Dos registros seguidos de la misma regla y acción son la misma limpieza si distan menos que esto. */
export const SAME_RUN_MS = 10 * 60 * 1000;

/** A dónde fue lo limpiado. */
export type Destination = 'recycle' | 'permanent' | 'tool' | 'bin' | 'cloud' | 'note';

export interface HistoryItem {
  path: string | null;
  size: number;
  kind: ResultKind;
  /** Motivo traducible de «Omitido» o «Rechazado», si se reconoce. */
  reason: MessageKey | null;
  /** Texto de `untrusted_after`: la herramienta cambió tras comprobarla. */
  untrustedAfter: string | null;
  dryRun: boolean;
  /** Lo que quedó dentro de una carpeta limpiada por partes. */
  stayed: number;
}

export interface HistoryEntry {
  key: string;
  /** Hora del registro más reciente de la tanda (ms), o `null` si no se pudo leer. */
  time: number | null;
  ruleId: string | null;
  /** Letra de la unidad si todas las rutas son de la misma. */
  drive: string | null;
  destination: Destination;
  items: HistoryItem[];
  /** Bytes que salieron de su sitio, a la Papelera o borrados (no cuenta lo omitido ni lo fallido). */
  movedBytes: number;
  /** Estado de la tanda entera; `partial` cuando unos elementos fueron bien y otros no. */
  kind: ResultKind | 'partial';
  dryRun: boolean;
}

const DESTINATION: Record<string, Destination> = {
  recycle: 'recycle',
  permanent_delete: 'permanent',
  command: 'tool',
  empty_recycle_bin: 'bin',
  // «Liberar espacio» de la nube (REQ-088): nada se borra, el contenido queda solo en la nube.
  dehydrate: 'cloud',
  note: 'note',
};

const REASONS: Record<string, MessageKey> = {
  vanished: 'history.reason.vanished',
  inuse: 'history.reason.inUse',
  in_use: 'history.reason.inUse',
  cloud: 'history.reason.cloud',
  reparsecomponent: 'history.reason.link',
  reparseitem: 'history.reason.link',
  identitychanged: 'history.reason.changed',
  pathchanged: 'history.reason.changed',
  othervolume: 'history.reason.otherVolume',
  rootunavailable: 'history.reason.rootUnavailable',
  contentchanged: 'history.reason.changed',
  keptcopymissing: 'history.reason.keptCopy',
  volumechanged: 'history.reason.otherVolume',
  protected: 'history.reason.protected',
  invalidpath: 'history.reason.notAllowed',
  outsideroot: 'history.reason.notAllowed',
  removablevolume: 'history.reason.notAllowed',
  unknownvolume: 'history.reason.notAllowed',
  networkvolume: 'history.reason.notAllowed',
  unknownrule: 'history.reason.notAllowed',
  notfilerule: 'history.reason.notAllowed',
  notexecutable: 'history.reason.notAllowed',
  permanentnotallowed: 'history.reason.notAllowed',
  permanentnotconfirmed: 'history.reason.notAllowed',
  // `command_not_run:<motivo>` y `command_ran:error`.
  hash_changed: 'cleanup.results.notRun.hash_changed',
  not_verified: 'cleanup.results.notRun.not_verified',
  manual_approval_not_allowed: 'cleanup.results.notRun.manual_approval_not_allowed',
  guide: 'cleanup.results.notRun.guide',
  blocked: 'cleanup.results.notRun.blocked',
  no_runner: 'cleanup.results.notRun.no_runner',
  tool_in_use: 'cleanup.results.notRun.tool_in_use',
  cancelled: 'cleanup.results.notRun.cancelled',
  excluded_inside: 'cleanup.results.notRun.excluded_inside',
  protected_inside: 'cleanup.results.notRun.protected_inside',
};

const MOVED: ReadonlySet<ResultKind> = new Set([
  'recycled',
  'contentsRecycled',
  'freed',
  'partiallyFreed',
]);

export const DEST_LABEL: Record<Destination, MessageKey> = {
  recycle: 'history.dest.recycle',
  permanent: 'history.dest.permanent',
  tool: 'history.dest.tool',
  bin: 'history.dest.bin',
  cloud: 'history.dest.cloud',
  note: 'history.dest.note',
};

/** Salió de su sitio, o lo limpió su herramienta. */
export function isDone(item: HistoryItem): boolean {
  return MOVED.has(item.kind) || item.kind === 'commandRan';
}

/** Códigos de Windows de un disco que ya no está (extraído, desconectado, recurso de red caído). */
const DRIVE_GONE = new Set(['21', '15', '55', '1167', '433', '53', '64']);

/**
 * Errores de Windows con un motivo propio: 5 (acceso denegado), 32 y 33 (en uso), 112 y 39 (disco
 * lleno) y los de un disco que ya no está. La misma lista que `disk_fault.rs` en el motor.
 */
function windowsReason(code: string): MessageKey {
  if (code === '5') return 'history.reason.accessDenied';
  if (code === '112' || code === '39') return 'history.reason.diskFull';
  if (DRIVE_GONE.has(code)) return 'history.reason.driveGone';
  return code === '32' || code === '33' ? 'history.reason.inUse' : 'history.reason.windowsError';
}

export function reasonOf(result: string, detail: string | null): MessageKey | null {
  const fromToken = result.split(':')[1];
  if (result === 'command_ran:error') return 'history.reason.toolError';
  if (result === 'command_not_run:error') return 'cleanup.results.notRun.error';
  const windows = detail?.match(/^(?:win32=|OpenFailed\()(-?\d+)/)?.[1];
  if (windows !== undefined) return windowsReason(windows);
  const raw = fromToken ?? detail?.match(/^[A-Za-z]+/)?.[0] ?? '';
  return REASONS[raw.toLowerCase()] ?? null;
}

/** Hora del registro: ISO con zona, o `null` si no se entiende. */
export function recordTime(record: OplogRecord): number | null {
  const text = recordText(record, 'time', 'ts');
  if (text === null) return null;
  const ms = Date.parse(text);
  return Number.isNaN(ms) ? null : ms;
}

function driveOf(path: string | null): string | null {
  const match = path?.match(/^([A-Za-z]):/);
  return match?.[1] === undefined ? null : match[1].toUpperCase();
}

/** Lo que ganó el disco, que el motor apunta al final del detalle; enviar a la Papelera no gana nada. */
function diskFreed(record: OplogRecord, detail: string | null): number | null {
  if (recordText(record, 'action', 'op') === 'recycle') return null;
  const match = detail?.match(/(?:^| \| )disk_freed=(\d{1,15})$/);
  return match?.[1] === undefined ? null : Number(match[1]);
}

function itemOf(record: OplogRecord): HistoryItem {
  const result = recordText(record, 'result') ?? '';
  const detail = recordText(record, 'detail');
  const before = record['size'];
  const won = diskFreed(record, detail);
  // Una herramienta parada que ya había liberado espacio: la misma cuenta que el resultado (0.4.2).
  const stopped = result === 'command_not_run:cancelled' && (won ?? 0) >= STOPPED_FREED_MIN;
  const kind = stopped ? 'partiallyFreed' : resultKind(result);
  const measured =
    won !== null && (kind === 'commandRan' || kind === 'freed' || kind === 'partiallyFreed');
  return {
    path: recordText(record, 'path'),
    // `size` es lo que ocupaba antes; lo que se ganó es lo medido en el disco.
    size: measured ? won : typeof before === 'number' && before > 0 ? before : 0,
    kind,
    reason:
      stopped || kind === 'skipped' || kind === 'failed' || kind === 'notRun'
        ? reasonOf(result, detail)
        : null,
    untrustedAfter: untrustedAfterOf(detail),
    dryRun: record['dry_run'] === true,
    stayed:
      kind === 'contentsRecycled' || kind === 'partiallyFreed'
        ? Number(detail?.match(/\bfailed=(\d{1,9})\b/)?.[1] ?? 0)
        : 0,
  };
}

function runKind(items: HistoryItem[]): ResultKind | 'partial' {
  const kinds = new Set(items.map((i) => i.kind));
  if (kinds.size === 1) return items[0]?.kind ?? 'other';
  const good = items.filter((i) => MOVED.has(i.kind) || i.kind === 'commandRan').length;
  if (good === items.length && items.every((i) => MOVED.has(i.kind))) return 'recycled';
  if (good === 0) return items.some((i) => i.kind === 'failed') ? 'failed' : 'skipped';
  return 'partial';
}

/**
 * Agrupa los registros (del más nuevo al más viejo, como los entrega el backend) en entradas:
 * registros seguidos de la misma regla y acción, con horas cercanas.
 */
export function groupHistory(records: readonly OplogRecord[], keyPrefix = ''): HistoryEntry[] {
  const entries: HistoryEntry[] = [];
  let current: { entry: HistoryEntry; oldest: number | null; rule: string; action: string } | null =
    null;
  records.forEach((record, index) => {
    const rule = recordText(record, 'rule', 'rule_id') ?? '';
    const action = recordText(record, 'action', 'op') ?? '';
    const time = recordTime(record);
    const item = itemOf(record);
    const joins =
      current !== null &&
      current.rule === rule &&
      current.action === action &&
      current.entry.dryRun === item.dryRun &&
      current.oldest !== null &&
      time !== null &&
      current.oldest - time <= SAME_RUN_MS;
    if (current !== null && joins) {
      current.entry.items.push(item);
      current.oldest = time;
      return;
    }
    const entry: HistoryEntry = {
      key: `${keyPrefix}${index}`,
      time,
      ruleId: rule === '' ? null : rule,
      drive: null,
      destination: DESTINATION[action] ?? 'note',
      items: [item],
      movedBytes: 0,
      kind: 'other',
      dryRun: item.dryRun,
    };
    entries.push(entry);
    current = { entry, oldest: time, rule, action };
  });
  for (const entry of entries) {
    const drives = new Set(entry.items.map((i) => driveOf(i.path)));
    entry.drive = drives.size === 1 ? ([...drives][0] ?? null) : null;
    entry.movedBytes = entry.items.reduce(
      (sum, i) => (MOVED.has(i.kind) || i.kind === 'commandRan' ? sum + i.size : sum),
      0,
    );
    entry.kind = runKind(entry.items);
  }
  return entries;
}

/** Una fila del Historial: una limpieza o, en lo anterior a la 0.4, todas las de un día. */
export interface HistoryRun {
  key: string;
  /** Los registros son de un día entero, no de una limpieza. */
  day: boolean;
  time: number | null;
  entries: HistoryEntry[];
  /** Registros que el motor dejó fuera por ser demasiados. */
  omitted: number;
  recycledBytes: number;
  permanentBytes: number;
  cloudBytes: number;
  /** Lo que dicen haber liberado las herramientas, si se lanzó alguna. */
  toolBytes: number | null;
  emptiedBin: boolean;
  /** Lo que liberó vaciar la Papelera. */
  binBytes: number;
  /** Elementos que no se limpiaron. */
  left: number;
  dryRun: boolean;
  /** Mandó algo a la Papelera y no consta que se vaciara después. */
  restorable: boolean;
}

const ALL_DRIVES = '*';

/** Las filas, de la más reciente a la más antigua; `runs` tiene que empezar por la última limpieza. */
export function describeRuns(runs: readonly OplogRun[]): HistoryRun[] {
  // Discos cuya Papelera se vació después de lo que se está mirando.
  const emptied = new Set<string>();
  return runs.map((run, index) => {
    const entries = groupHistory(run.records, `${index}-`);
    const real = entries.filter((e) => !e.dryRun);
    const sum = (destination: Destination) =>
      real.reduce((n, e) => (e.destination === destination ? n + e.movedBytes : n), 0);
    let restorable = false;
    for (const entry of real) {
      if (!entry.items.some((i) => MOVED.has(i.kind))) continue;
      if (entry.destination === 'bin') emptied.add(entry.drive ?? ALL_DRIVES);
      else if (entry.destination === 'recycle') {
        restorable ||= !emptied.has(ALL_DRIVES) && !emptied.has(entry.drive ?? ALL_DRIVES);
      }
    }
    const tools = real.filter((e) => e.destination === 'tool' && e.items.some(isDone));
    const untouched = (item: HistoryItem) =>
      !MOVED.has(item.kind) && item.kind !== 'commandRan' && item.kind !== 'nothing';
    return {
      key: `${index}-${run.id}`,
      day: run.day,
      time: entries[0]?.time ?? null,
      entries,
      omitted: run.omitted ?? 0,
      recycledBytes: sum('recycle'),
      permanentBytes: sum('permanent'),
      cloudBytes: sum('cloud'),
      toolBytes: tools.length === 0 ? null : tools.reduce((n, e) => n + e.movedBytes, 0),
      binBytes: sum('bin'),
      emptiedBin: real.some(
        (e) => e.destination === 'bin' && e.items.some((i) => MOVED.has(i.kind)),
      ),
      left: real
        .filter((e) => e.destination !== 'note')
        .flatMap((e) => e.items)
        .reduce((n, i) => n + (untouched(i) ? 1 : i.stayed), 0),
      dryRun: entries.length > 0 && real.length === 0,
      restorable,
    };
  });
}
