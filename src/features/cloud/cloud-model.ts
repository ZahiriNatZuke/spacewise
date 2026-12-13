// Lógica pura del panel de la nube: qué carpetas de sincronización son de una unidad.
import type { CloudProvider, DriveFsDto, SyncRootDto } from '../../ipc/types';
import type { MessageKey } from '../../i18n';

/** Las carpetas de sincronización que están en la unidad `letter`. */
export function rootsOnDrive(roots: readonly SyncRootDto[], letter: string): SyncRootDto[] {
  const prefix = `${letter.toUpperCase()}:`;
  return roots.filter((r) => r.path.toUpperCase().startsWith(prefix));
}

export const PROVIDER_LABEL: Record<CloudProvider, MessageKey> = {
  onedrive: 'cloud.provider.onedrive',
  google_drive: 'cloud.provider.google_drive',
  dropbox: 'cloud.provider.dropbox',
  icloud: 'cloud.provider.icloud',
  box: 'cloud.provider.box',
  other: 'cloud.provider.other',
};

/**
 * Tamaño a partir del cual la caché local de Google Drive para ordenadores merece la guía para
 * reducirla. Por debajo, en una unidad física, como mucho se nombra en una línea.
 */
export const DRIVEFS_NOTICE_BYTES = 1024 ** 3;

/**
 * Cómo se enseña la caché de Google Drive en el panel de una unidad: `full` con la guía, `line` en
 * una línea discreta (solo si la sección ya existe por otra razón) o nada. En la unidad virtual de
 * Google Drive se enseña siempre entera (REQ-087).
 */
export function drivefsDisplay(
  drivefs: DriveFsDto | undefined,
  letter: string,
  cloudDrive: boolean,
): 'full' | 'line' | null {
  if (drivefs === undefined) return null;
  if (cloudDrive) return 'full';
  if (drivefs.drive.toUpperCase() !== letter.toUpperCase()) return null;
  return drivefs.content_cache_bytes >= DRIVEFS_NOTICE_BYTES ? 'full' : 'line';
}

/**
 * Qué frase nombra dónde está la caché de Google Drive: «en esta unidad» solo si es la que se está
 * mirando; si está en otra (la unidad virtual G: tiene la caché en C:), la nombra por su letra; sin
 * letra conocida, «en este equipo».
 */
export function drivefsTextKey(
  drivefs: DriveFsDto,
  letter: string,
): 'cloud.drivefsText' | 'cloud.drivefsTextOther' | 'cloud.drivefsTextUnknown' {
  if (drivefs.drive === '') return 'cloud.drivefsTextUnknown';
  return drivefs.drive.toUpperCase() === letter.toUpperCase()
    ? 'cloud.drivefsText'
    : 'cloud.drivefsTextOther';
}
