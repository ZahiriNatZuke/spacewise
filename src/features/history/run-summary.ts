// Lo que dibujan los gráficos del Historial: cada limpieza resumida por «qué» y «cuánto».
import type { MessageKey } from '../../i18n';
import { RESULT_LABEL } from '../cleanup/cleanup-model';
import {
  isDone,
  type Destination,
  type HistoryEntry,
  type HistoryItem,
  type HistoryRun,
} from './history-model';

/** Una barra del detalle: todo lo de la misma regla que fue al mismo sitio en esa limpieza. */
export interface RunGroup {
  key: string;
  /** Entrada que da nombre al grupo. */
  entry: HistoryEntry;
  destination: Destination;
  dryRun: boolean;
  /** De mayor a menor. */
  items: HistoryItem[];
  doneBytes: number;
  leftBytes: number;
  /** Elementos que se quedaron dentro de carpetas limpiadas en parte. */
  stayed: number;
  /** Por qué se quedó lo que se quedó, sin repetir. */
  reasons: MessageKey[];
}

export interface RunSummary {
  /** Se limpió al menos algo, de mayor a menor. */
  done: RunGroup[];
  /** No se limpió nada, de mayor a menor. */
  left: RunGroup[];
  /** Con qué se comparan todas las barras. */
  maxBytes: number;
}

/** Un aviso del motor sin ruta ni resultado que se entienda no dice nada a quien mira la pantalla. */
const isNoise = (entry: HistoryEntry) =>
  entry.destination === 'note' &&
  entry.items.every((i) => i.path === null && i.kind === 'other' && i.untrustedAfter === null);

export function summarizeRun(run: HistoryRun): RunSummary {
  const groups = new Map<string, RunGroup>();
  for (const entry of run.entries) {
    if (isNoise(entry)) continue;
    const key = `${entry.ruleId ?? ''}|${entry.destination}|${entry.dryRun}`;
    let group = groups.get(key);
    if (group === undefined) {
      group = {
        key,
        entry,
        destination: entry.destination,
        dryRun: entry.dryRun,
        items: [],
        doneBytes: 0,
        leftBytes: 0,
        stayed: 0,
        reasons: [],
      };
      groups.set(key, group);
    }
    group.items.push(...entry.items);
  }
  const all = [...groups.values()];
  for (const group of all) {
    group.items.sort((a, b) => b.size - a.size);
    for (const item of group.items) {
      if (isDone(item)) {
        group.doneBytes += item.size;
        group.stayed += item.stayed;
      } else group.leftBytes += item.size;
      const reason = item.reason ?? (isDone(item) ? null : RESULT_LABEL[item.kind]);
      if (reason !== null && !group.reasons.includes(reason)) group.reasons.push(reason);
    }
  }
  const size = (g: RunGroup) => g.doneBytes + g.leftBytes;
  all.sort((a, b) => b.doneBytes - a.doneBytes || size(b) - size(a));
  return {
    done: all.filter((g) => g.items.some(isDone)),
    left: all.filter((g) => !g.items.some(isDone)),
    maxBytes: Math.max(0, ...all.map(size)),
  };
}

/** Una columna del gráfico de limpiezas. */
export interface RunColumn {
  run: HistoryRun;
  /** Ya no ocupa: borrado, limpiado por su herramienta, en la nube o Papelera vaciada. */
  freed: number;
  /** Fue a la Papelera: sigue ocupando hasta vaciarla. */
  recycled: number;
}

/** De la más antigua a la más reciente, como se lee una línea de tiempo. Sin simulaciones. */
export function runColumns(runs: readonly HistoryRun[]): RunColumn[] {
  return runs
    .filter((run) => !run.dryRun)
    .map((run) => ({
      run,
      freed: run.permanentBytes + run.cloudBytes + run.binBytes + (run.toolBytes ?? 0),
      recycled: run.recycledBytes,
    }))
    .reverse();
}

/** Parte de `max` en tanto por ciento; lo que existe se ve siempre, aunque sea minúsculo. */
export function share(bytes: number, max: number): number {
  if (bytes <= 0 || max <= 0) return 0;
  return Math.max(0.5, (bytes / max) * 100);
}

/** Marcas de un eje que empieza en 0, en pasos redondos: de dos a cuatro, y la última cubre `max`. */
export function niceTicks(max: number): number[] {
  if (max <= 0) return [0];
  const unit = 1024 ** Math.max(0, Math.floor(Math.log(max) / Math.log(1024)));
  const rough = max / unit / 3;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map((n) => n * power).find((n) => n >= rough)!;
  const count = Math.ceil(max / unit / step - 1e-9);
  return Array.from({ length: count + 1 }, (_, i) => i * step * unit);
}
