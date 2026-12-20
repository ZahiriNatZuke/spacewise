// Resumen del último análisis de cada unidad, para cuando no hay escaneo guardado en disco (el
// motor guarda el árbol completo en la carpeta de datos, REQ-082). Aquí queda únicamente el resumen:
// el reparto por categoría, cuánto se podía recuperar y la fecha. Ninguna ruta ni nombre de
// archivo. Va en `localStorage`, dentro del perfil de WebView2 que «Borrar datos locales» elimina.
import type { SizeMode } from '../../app/state';
import { APP_PROFILE, type Profile } from '../../lib/profile-storage';
import { SEGMENT_ORDER, type Segment } from './model';

const PREFIX = 'spacewise.lastScan.';
// 2: `freeableBytes` cuenta solo lo que Spacewise limpia, sin sumar dos veces lo anidado.
const VERSION = 2;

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
  /** Esa cifra es un máximo: una parte la decide una herramienta. Falta en lo guardado por la 0.3. */
  freeableUpTo?: boolean;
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
export function loadLastScan(letter: string, profile: Profile = APP_PROFILE): SavedScan | null {
  let raw: string | null;
  try {
    raw = profile.get(keyOf(letter));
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
export function saveLastScan(scan: SavedScan, profile: Profile = APP_PROFILE): void {
  try {
    profile.set(keyOf(scan.letter), JSON.stringify(scan));
  } catch {
    // Sin almacenamiento solo se pierde la vista previa del próximo arranque.
  }
}
