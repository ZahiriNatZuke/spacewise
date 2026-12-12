// Lógica pura del panel de la nube: qué carpetas de sincronización son de una unidad.
import type { CloudProvider, SyncRootDto } from '../../ipc/types';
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
