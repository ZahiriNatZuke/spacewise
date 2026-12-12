/** Prefijo de las claves del mapa de carpetas de la 0.2.1, sustituido por el escaneo guardado. */
export const FOLDER_MAP_PREFIX = 'spacewise.folderMap.';

/**
 * Borra del almacenamiento local los mapas de carpetas de la 0.2.1 (REQ-085): la 0.3.0 guarda el
 * último escaneo completo de cada unidad en el disco del equipo y ya no los usa.
 */
export function removeFolderMaps(storage?: Storage): void {
  try {
    const store = storage ?? window.localStorage;
    const keys: string[] = [];
    for (let i = 0; i < store.length; i += 1) {
      const key = store.key(i);
      if (key !== null && key.startsWith(FOLDER_MAP_PREFIX)) keys.push(key);
    }
    for (const key of keys) store.removeItem(key);
  } catch {
    // Sin almacenamiento no hay nada que borrar.
  }
}
