// Modelo del gráfico de espacio usado por unidad (REQ-086): solo cálculos, sin React.
import type { HistoryPointDto } from '../../ipc/types';

/** Lienzo del gráfico: el ancho de la página, para que el texto salga a su tamaño. */
export const CHART = { width: 820, height: 180, left: 64, right: 72, top: 12, bottom: 28 } as const;

export interface PlotPoint {
  x: number;
  y: number;
  point: HistoryPointDto;
}

export interface UsagePlot {
  points: PlotPoint[];
  /** Polilínea de la serie, `M x y L x y ...`; vacía sin puntos. */
  path: string;
  /** La misma línea cerrada contra el eje, para el relleno. */
  area: string;
  /** Capacidad que fija el eje: la mayor de los puntos (el eje empieza siempre en 0). */
  capacity: number;
  /** Marcas del eje Y: 0, la mitad y la capacidad, con su altura. */
  ticks: { value: number; y: number }[];
  /** Altura de la línea de capacidad. */
  capacityY: number;
}

/** Un punto por día: el último análisis de cada uno (REQ-025). Llegan del más viejo al más nuevo. */
export function dailyPoints(points: readonly HistoryPointDto[]): HistoryPointDto[] {
  const days = new Map<string, HistoryPointDto>();
  for (const point of points) days.set(new Date(point.taken_at_ms).toDateString(), point);
  return [...days.values()];
}

/**
 * Coloca los puntos: X por fecha (un solo punto queda centrado), Y por espacio usado sobre un eje
 * que va de 0 a la capacidad, para que la pendiente no exagere cambios pequeños.
 */
export function plotUsage(points: readonly HistoryPointDto[]): UsagePlot {
  const plotW = CHART.width - CHART.left - CHART.right;
  const plotH = CHART.height - CHART.top - CHART.bottom;
  const bottom = CHART.top + plotH;
  const capacity = Math.max(1, ...points.map((p) => p.capacity));
  const yOf = (value: number) => bottom - (Math.min(value, capacity) / capacity) * plotH;
  const first = points[0]?.taken_at_ms ?? 0;
  const last = points.at(-1)?.taken_at_ms ?? 0;
  const span = last - first;
  const placed = points.map((point, i) => ({
    x:
      span > 0
        ? CHART.left + ((point.taken_at_ms - first) / span) * plotW
        : points.length === 1
          ? CHART.left + plotW / 2
          : CHART.left + (i / Math.max(1, points.length - 1)) * plotW,
    y: yOf(point.used),
    point,
  }));
  const path = placed
    .map((p, i) => `${i === 0 ? 'M' : 'L'}${p.x.toFixed(1)} ${p.y.toFixed(1)}`)
    .join(' ');
  return {
    points: placed,
    path,
    area:
      placed.length === 0
        ? ''
        : `${path} L${placed[placed.length - 1]!.x.toFixed(1)} ${bottom} L${placed[0]!.x.toFixed(1)} ${bottom} Z`,
    capacity,
    ticks: [0, capacity / 2, capacity].map((value) => ({ value, y: yOf(value) })),
    capacityY: yOf(capacity),
  };
}

/** Diferencia con signo entre dos tamaños, para «+4 GB» o «−2 GB». */
export function signedDelta(before: number, after: number): { sign: '+' | '−'; size: number } {
  return after >= before
    ? { sign: '+', size: after - before }
    : { sign: '−', size: before - after };
}
