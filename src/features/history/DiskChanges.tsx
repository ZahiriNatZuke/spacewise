import type { ReactNode } from 'react';

import { useI18n } from '../../i18n';
import type { FolderDeltaDto, IpcApi, VolumeHistoryDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { signedDelta } from './usage-model';
import { useScanHistory } from './useScanHistory';
import './history.css';

/** Separador de rutas de Windows. */
const SEP = String.fromCharCode(92);

/** Una carpeta del análisis en memoria, con las que la contienen desde la raíz del disco. */
export interface FolderGoal {
  scanId: number;
  letter: string;
  folders: readonly { id: number; name: string }[];
}

interface DiskChangesProps {
  api: IpcApi;
  letter: string;
  /** Cuándo acabó el análisis que se ve: solo se enseña lo que cambió hasta él. */
  analyzedAt: number;
  /** Análisis que Explorar puede enseñar ahora; los enlaces son solo de él. */
  mapId: number | null;
  onOpenFolder?: (goal: FolderGoal) => void;
}

/**
 * Las carpetas que más cambiaron desde el análisis anterior, que llevan al mapa si siguen en él
 * (REQ-025).
 */
export function DiskChanges({ api, letter, analyzedAt, mapId, onOpenFolder }: DiskChangesProps) {
  const { t, dateTime } = useI18n();
  const { history, failed } = useScanHistory(api, mapId);
  if (failed) {
    return (
      <Block>
        <p className="history-note" role="status">
          {t('history.usage.error')}
        </p>
      </Block>
    );
  }
  const volume = history?.volumes.find((v) => v.letter === letter);
  if (volume?.unreadable === true) {
    return (
      <Block>
        <p className="history-note" role="status">
          {t('history.usage.unreadable')}
        </p>
      </Block>
    );
  }
  // El extracto se escribe después de avisar del fin del análisis: hasta entonces, el último que hay
  // es el de antes y su comparación no es la de lo que se ve.
  if (volume === undefined || volume.points.at(-1)?.taken_at_ms !== analyzedAt) return null;
  const { growth } = volume;
  if (growth === undefined) {
    return (
      <Block>
        <p className="history-note">{t('history.usage.onlyOne')}</p>
      </Block>
    );
  }
  const changes = [...growth.grew, ...growth.shrank];
  const open = volume.scan_id !== undefined && volume.scan_id === mapId ? onOpenFolder : undefined;
  return (
    <Block>
      <p className="history-note">
        {[
          t('history.usage.since', { date: dateTime(growth.from_ms) }),
          changes.length === 0 ? t('history.usage.noChange') : null,
          open !== undefined && changes.some((c) => c.nodes !== undefined)
            ? t('history.usage.hint')
            : null,
        ]
          .filter((part) => part !== null)
          .join(' ')}
      </p>
      {changes.length > 0 && (
        <ul className="usage-deltas">
          {changes.map((change) => (
            <Delta key={change.path} change={change} volume={volume} onOpenFolder={open} />
          ))}
        </ul>
      )}
    </Block>
  );
}

function Block({ children }: { children: ReactNode }) {
  const { t } = useI18n();
  return (
    <section className="history-block disk-changes" aria-labelledby="disk-changes-title">
      <h2 id="disk-changes-title">{t('history.usage.changes')}</h2>
      {children}
    </section>
  );
}

function Delta({
  change,
  volume,
  onOpenFolder,
}: {
  change: FolderDeltaDto;
  volume: VolumeHistoryDto;
  onOpenFolder?: (goal: FolderGoal) => void;
}) {
  const { t, bytes } = useI18n();
  const delta = signedDelta(change.before, change.after);
  const path = `${volume.letter}:${SEP}${change.path}`;
  const names = change.path.split(SEP);
  const { nodes } = change;
  const scanId = volume.scan_id;
  const goal =
    onOpenFolder !== undefined && scanId !== undefined && nodes?.length === names.length
      ? {
          scanId,
          letter: volume.letter,
          folders: nodes.map((id, i) => ({ id, name: names[i] ?? '' })),
        }
      : null;
  return (
    <li>
      {goal !== null ? (
        <button type="button" className="link-btn usage-path" onClick={() => onOpenFolder?.(goal)}>
          <UntrustedText value={path} />
        </button>
      ) : (
        <span className="usage-path">
          <UntrustedText value={path} selectable />
          {onOpenFolder !== undefined && (
            <span className="usage-gone">{` · ${t('history.usage.gone')}`}</span>
          )}
        </span>
      )}
      <span className="num usage-sub">
        {t('history.usage.fromTo', {
          before: bytes(change.before),
          after: bytes(change.after),
        })}
      </span>
      <span className="num usage-delta" data-dir={delta.sign === '+' ? 'up' : 'down'}>
        {`${delta.sign}${bytes(delta.size)}`}
      </span>
    </li>
  );
}
