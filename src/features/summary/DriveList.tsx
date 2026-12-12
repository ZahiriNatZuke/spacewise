import type { CloudDrive, DriveDto } from '../../ipc/types';
import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';

/**
 * Formato que impide escanear la unidad (FAT32, exFAT...), o `null`. Lo decide el backend
 * (`scannable`): NTFS en unidades fijas y extraíbles, cualquiera en red. Una unidad virtual de la
 * nube tampoco se escanea, pero no por su formato (REQ-087).
 */
export function unsupportedFormat(d: DriveDto): string | null {
  if (d.scannable || d.cloud !== undefined) return null;
  const fs = d.filesystem ?? '';
  return fs !== '' ? fs : null;
}

/** La unidad se puede escanear (REQ-087, REQ-099). */
export function canScan(d: DriveDto): boolean {
  return d.scannable && d.cloud === undefined;
}

/** Nombre del proveedor de una unidad virtual de la nube. */
export const CLOUD_DRIVE_NAME: Record<CloudDrive, string> = { google_drive: 'Google Drive' };

interface Props {
  drives: DriveDto[];
  selected: string | null;
  onSelect: (letter: string) => void;
}

/** Unidades con capacidad y espacio libre (REQ-001). */
export function DriveList({ drives, selected, onSelect }: Props) {
  const { t, bytes } = useI18n();
  return (
    <ul className="drive-list" aria-label={t('summary.drivesTitle')}>
      {drives.map((d) => {
        const usedFraction = d.total_bytes > 0 ? (d.total_bytes - d.free_bytes) / d.total_bytes : 0;
        const unsupported = unsupportedFormat(d);
        return (
          <li key={d.letter}>
            <button
              type="button"
              className="drive-card"
              aria-pressed={selected === d.letter}
              onClick={() => onSelect(d.letter)}
            >
              <span className="drive-name">
                <UntrustedText value={`${d.letter}:`} />
                {d.class === 'removable' && <span className="tag">{t('drives.removable')}</span>}
                {d.class === 'network' && <span className="tag">{t('drives.network')}</span>}
                {d.cloud !== undefined && (
                  <span className="tag">
                    {t('drives.cloud', { provider: CLOUD_DRIVE_NAME[d.cloud] })}
                  </span>
                )}
                {unsupported !== null && (
                  <span className="tag">{t('drives.unsupportedFormat', { fs: unsupported })}</span>
                )}
              </span>
              <span className="mini-bar" aria-hidden="true">
                <span className="mini-bar-fill" style={{ width: `${usedFraction * 100}%` }} />
              </span>
              <span className="num">
                {t('summary.driveCapacity', {
                  free: bytes(d.free_bytes),
                  total: bytes(d.total_bytes),
                })}
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
