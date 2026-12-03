import { useSyncExternalStore } from 'react';

/**
 * Patrones para daltonismo: rayas y puntos sobre las zonas de color que distinguen categorías o
 * riesgo. Apagado por defecto. `Settings` no tiene un campo para esto, así que se guarda en
 * `localStorage` (clave `spacewise.colorPatterns`) y se marca en `<html data-patterns="on">`,
 * que es lo que lee el CSS.
 */
export const COLOR_PATTERNS_KEY = 'spacewise.colorPatterns';

const listeners = new Set<() => void>();

function stored(): boolean {
  try {
    return window.localStorage.getItem(COLOR_PATTERNS_KEY) === 'on';
  } catch {
    return false;
  }
}

let current = false;
let started = false;

function paint(): void {
  if (current) document.documentElement.setAttribute('data-patterns', 'on');
  else document.documentElement.removeAttribute('data-patterns');
}

/** Lee la preferencia guardada y la aplica; se llama una vez al arrancar. */
export function initColorPatterns(): void {
  current = stored();
  started = true;
  paint();
}

export function setColorPatterns(on: boolean): void {
  current = on;
  started = true;
  try {
    if (on) window.localStorage.setItem(COLOR_PATTERNS_KEY, 'on');
    else window.localStorage.removeItem(COLOR_PATTERNS_KEY);
  } catch {
    // Sin almacenamiento: se aplica igual en esta sesión.
  }
  paint();
  listeners.forEach((listener) => listener());
}

function snapshot(): boolean {
  if (!started) initColorPatterns();
  return current;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useColorPatterns(): [boolean, (on: boolean) => void] {
  const on = useSyncExternalStore(subscribe, snapshot, () => false);
  return [on, setColorPatterns];
}
