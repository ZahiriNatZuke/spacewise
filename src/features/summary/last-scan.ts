// Último análisis de cada unidad, guardado en este equipo para enseñarlo al abrir la app.
// El análisis completo vive solo en memoria (y uno a la vez); aquí queda únicamente el resumen:
// el reparto por categoría, cuánto se podía recuperar y la fecha. Ninguna ruta ni nombre de
// archivo (el mapa de carpetas para Explorar va aparte, en explorer/folder-map.ts). Va en `localStorage`, dentro del perfil de WebView2 que «Borrar datos locales» elimina.
import type { SizeMode } from '../../app/state';
import { SEGMENT_ORDER, type Segment } from './model';

const PREFIX = 'spacewise.lastScan.';
const VERSION = 1;

export interface SavedScan {
  version: typeof VERSION;
  letter: string;
  /** Cuándo terminó el análisis (ms desde la época Unix). */
  finishedAtMs: number;
  elapsedMs: number;
  files: number;
  /** Modo de tamaño con el que se calcularon los segmentos. */
  sizeMode: SizeMode;
  segments: Segment[];
  /** Lo que el análisis ofrecía recuperar. */
  freeableBytes: number;
  /** Lo que se limpió sobre ese análisis después de hacerlo. */
  cleanedBytes: number;
}

const KEYS = new Set<string>(SEGMENT_ORDER);
const LETTER = /^[A-Z]$/;

function keyOf(letter: string): string {
  return `${PREFIX}${letter.toUpperCase()}`;
}

function count(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0;
}

function isSegment(value: unknown): value is Segment {
  if (typeof value !== 'object' || value === null) return false;
  const s = value as Record<string, unknown>;
  return (
    typeof s.key === 'string' &&
    KEYS.has(s.key) &&
    count(s.bytes) &&
    count(s.fraction) &&
    s.fraction <= 1
  );
}

/** Lee y valida lo guardado; cualquier cosa rara (versión, forma, otra letra) cuenta como nada. */
export function loadLastScan(letter: string): SavedScan | null {
  let raw: string | null;
  try {
    raw = window.localStorage.getItem(keyOf(letter));
  } catch {
    return null;
  }
  if (raw === null) return null;
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return null;
  }
  if (typeof value !== 'object' || value === null) return null;
  const v = value as Record<string, unknown>;
  const ok =
    v.version === VERSION &&
    typeof v.letter === 'string' &&
    LETTER.test(v.letter) &&
    v.letter === letter.toUpperCase() &&
    count(v.finishedAtMs) &&
    count(v.elapsedMs) &&
    count(v.files) &&
    (v.sizeMode === 'disk' || v.sizeMode === 'logical') &&
    Array.isArray(v.segments) &&
    v.segments.every(isSegment) &&
    count(v.freeableBytes) &&
    count(v.cleanedBytes);
  return ok ? (value as SavedScan) : null;
}

/** Guarda el resumen; si el almacenamiento falla (lleno, deshabilitado), no pasa nada. */
export function saveLastScan(scan: SavedScan): void {
  try {
    window.localStorage.setItem(keyOf(scan.letter), JSON.stringify(scan));
  } catch {
    // Sin almacenamiento solo se pierde la vista previa del próximo arranque.
  }
}
