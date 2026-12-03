// Lógica pura del estado de escaneo: porcentaje, tiempo y segmentos de la barra en vivo.
import type { DriveDto, ProgressEvent } from '../../ipc/types';
import { COLOR_CATEGORIES } from './model';

/** Tope del porcentaje mientras el escaneo no termina: lo que Windows cuenta como usado es una estimación. */
export const MAX_LIVE_PERCENT = 99;

/** Bytes que Windows da por ocupados en el volumen. */
export function usedBytes(drive: Pick<DriveDto, 'total_bytes' | 'free_bytes'>): number {
  return Math.max(0, drive.total_bytes - drive.free_bytes);
}

/**
 * Porcentaje entero de lo analizado (bytes analizados / bytes ocupados), de 0 a 99 hasta terminar.
 * `null` (indeterminado) cuando lo analizado ya alcanza lo ocupado o no hay dato de lo ocupado: un
 * porcentaje recortado a 99 durante minutos mentiría sobre el avance.
 */
export function scanPercent(analyzedBytes: number, used: number): number | null {
  if (used <= 0 || analyzedBytes >= used) return null;
  return Math.min(MAX_LIVE_PERCENT, Math.max(0, Math.floor((analyzedBytes / used) * 100)));
}

/** `m:ss`, o `h:mm:ss` desde la hora. */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const s = total % 60;
  const m = Math.floor(total / 60) % 60;
  const h = Math.floor(total / 3600);
  const two = (n: number) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

export interface LiveSegment {
  key: (typeof COLOR_CATEGORIES)[number];
  bytes: number;
}

/** Bytes por categoría de la barra (orden fijo de los slots), sin las vacías. */
export function liveSegments(categories: readonly number[]): LiveSegment[] {
  return COLOR_CATEGORIES.map((key, i) => ({ key, bytes: Math.max(0, categories[i] ?? 0) })).filter(
    (s) => s.bytes > 0,
  );
}

/** Lo que el riel y la pantalla muestran del escaneo en curso de una unidad. */
export interface ScanLive {
  letter: string;
  /** 0 a 99; 0 cuando `indeterminate` (no hay porcentaje fiable). */
  percent: number;
  /** Lo analizado ya alcanza lo ocupado, o el recorrido acabó y se arma el resultado. */
  indeterminate: boolean;
  elapsedMs: number;
}

export function scanLiveOf(letter: string, drive: DriveDto, progress: ProgressEvent): ScanLive {
  const percent = progress.done ? null : scanPercent(progress.allocated_bytes, usedBytes(drive));
  return {
    letter,
    percent: percent ?? 0,
    indeterminate: percent === null,
    elapsedMs: progress.elapsed_ms,
  };
}
