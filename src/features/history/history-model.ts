// Lógica pura del Historial: convierte los registros crudos del registro de operaciones en
// entradas legibles (una por regla y tanda de limpieza) con sus elementos.
import type { MessageKey } from '../../i18n';
import type { OplogRecord } from '../../ipc/types';
import {
  recordText,
  resultKind,
  untrustedAfterOf,
  type ResultKind,
} from '../cleanup/cleanup-model';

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
};

const MOVED: ReadonlySet<ResultKind> = new Set([
  'recycled',
  'contentsRecycled',
  'freed',
  'partiallyFreed',
]);

/** Errores de Windows con un motivo propio: 5 (acceso denegado), 32 y 33 (en uso). */
function windowsReason(code: string): MessageKey {
  if (code === '5') return 'history.reason.accessDenied';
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

function itemOf(record: OplogRecord): HistoryItem {
  const result = recordText(record, 'result') ?? '';
  const detail = recordText(record, 'detail');
  const size = record['size'];
  const kind = resultKind(result);
  return {
    path: recordText(record, 'path'),
    size: typeof size === 'number' && size > 0 ? size : 0,
    kind,
    reason:
      kind === 'skipped' || kind === 'failed' || kind === 'notRun'
        ? reasonOf(result, detail)
        : null,
    untrustedAfter: untrustedAfterOf(detail),
    dryRun: record['dry_run'] === true,
  };
}

function runKind(items: HistoryItem[]): ResultKind | 'partial' {
  const kinds = new Set(items.map((i) => i.kind));
  if (kinds.size === 1) return items[0]?.kind ?? 'other';
  const good = items.filter((i) => MOVED.has(i.kind) || i.kind === 'commandRan').length;
  if (good === 0) return items.some((i) => i.kind === 'failed') ? 'failed' : 'skipped';
  return 'partial';
}

/**
 * Agrupa los registros (del más nuevo al más viejo, como los entrega el backend) en entradas:
 * registros seguidos de la misma regla y acción, con horas cercanas.
 */
export function groupHistory(records: readonly OplogRecord[], pageOffset: number): HistoryEntry[] {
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
      key: `${pageOffset + index}`,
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

/** Las limpiezas de un mismo día, con lo que liberaron entre todas. */
export interface HistoryDay {
  key: string;
  /** Hora de la entrada más reciente del día (ms), o `null` para las entradas sin fecha. */
  time: number | null;
  /** Bytes que salieron de su sitio ese día; las simulaciones no cuentan. */
  freedBytes: number;
  entries: HistoryEntry[];
}

/** Agrupa por día local las entradas, que llegan de la más reciente a la más antigua. */
export function groupByDay(entries: readonly HistoryEntry[]): HistoryDay[] {
  const days: HistoryDay[] = [];
  for (const entry of entries) {
    const key = entry.time === null ? 'unknown' : new Date(entry.time).toDateString();
    let day = days.at(-1);
    if (day === undefined || day.key !== key) {
      day = { key, time: entry.time, freedBytes: 0, entries: [] };
      days.push(day);
    }
    day.entries.push(entry);
    // Vaciar la Papelera libera lo que ya se contó al enviarlo a ella.
    if (!entry.dryRun && entry.destination !== 'bin') day.freedBytes += entry.movedBytes;
  }
  return days;
}
