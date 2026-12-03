import type { DriveDto } from '../../ipc/types';
import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';

/** Solo se escanean unidades NTFS; un formato leído que no lo es (FAT32, exFAT...) no se escanea. */
export function unsupportedFormat(d: DriveDto): string | null {
  const fs = d.filesystem ?? '';
  return fs !== '' && fs.toUpperCase() !== 'NTFS' ? fs : null;
}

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
