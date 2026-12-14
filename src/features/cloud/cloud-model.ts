// Lógica pura del panel de la nube: qué carpetas de sincronización son de una unidad.
import type { CloudProvider, DriveDto, DriveFsDto, SyncRootDto } from '../../ipc/types';
import type { MessageKey } from '../../i18n';
import { CLOUD_DRIVE_NAME } from '../summary/DriveList';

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
 * una línea discreta (solo si la sección ya existe por otra razón) o nada.
 */
export function drivefsDisplay(
  drivefs: DriveFsDto | undefined,
  letter: string,
): 'full' | 'line' | null {
  if (drivefs === undefined) return null;
  if (drivefs.drive.toUpperCase() !== letter.toUpperCase()) return null;
  return drivefs.content_cache_bytes >= DRIVEFS_NOTICE_BYTES ? 'full' : 'line';
}

/** Nombre de una unidad virtual de la nube: el del proveedor, tomado de aquí, y su letra. */
export function cloudDriveName(drive: Pick<DriveDto, 'cloud' | 'letter'>): string {
  const provider = drive.cloud === undefined ? '' : CLOUD_DRIVE_NAME[drive.cloud];
  return `${provider} (${drive.letter}:)`;
}
