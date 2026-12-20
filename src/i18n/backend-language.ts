import type { IpcApi } from '../ipc/types';
import { STORAGE_KEY, type Language } from './index';
import { isLanguage } from './languages';

function readLegacy(): Language | null {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    return isLanguage(saved) ? saved : null;
  } catch {
    return null;
  }
}

function removeLegacy(): void {
  try {
    window.localStorage.removeItem(STORAGE_KEY);
  } catch {
    // Sin almacenamiento: no hay nada que borrar.
  }
}

/**
 * Idioma guardado en los ajustes del backend. Si quedaba un valor viejo en `localStorage`, se
 * migra una vez (se guarda en el backend y se borra). Si el backend no responde, devuelve
 * `undefined` y el proveedor usa el idioma de Windows.
 */
export async function loadLanguage(api: IpcApi): Promise<Language | undefined> {
  let current;
  try {
    current = await api.getSettings();
  } catch {
    return undefined;
  }
  const legacy = readLegacy();
  if (legacy === null) return current.settings.language;
  if (legacy !== current.settings.language) {
    try {
      await api.setSettings({ ...current.settings, language: legacy });
    } catch {
      // Ajustes de solo lectura o rechazados: se usa el viejo y se reintenta en el próximo inicio.
      return legacy;
    }
  }
  removeLegacy();
  return legacy;
}

/** Guarda el idioma en el backend (lo comparte con el CLI). */
export async function saveLanguage(api: IpcApi, lang: Language): Promise<void> {
  const current = await api.getSettings();
  if (current.settings.language === lang) return;
  await api.setSettings({ ...current.settings, language: lang });
}
