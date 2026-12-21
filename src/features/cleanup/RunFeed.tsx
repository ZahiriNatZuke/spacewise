import { useI18n } from '../../i18n';
import type { MessageKey } from '../../i18n';
import type { CleanItemDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { reasonOf } from '../history/history-model';
import { resultKind } from './cleanup-model';
import { Icon } from './parts';

/** Cómo se cuenta un paso terminado: qué pasó y con qué cifra (0.4.1). */
export function feedLine(item: CleanItemDto): {
  ok: boolean;
  key: MessageKey;
  size: number | null;
  why: MessageKey | null;
} {
  const kind = resultKind(item.result);
  if (kind === 'recycled' || kind === 'contentsRecycled') {
    const sent = item.contents_bytes ?? item.size_on_disk;
    return item.bin_overflowed
      ? { ok: true, key: 'cleanup.feed.overflowed', size: item.disk_freed ?? sent, why: null }
      : { ok: true, key: 'cleanup.feed.toBin', size: sent, why: null };
  }
  if (kind === 'freed' || kind === 'commandRan' || kind === 'partiallyFreed') {
    return item.disk_freed === undefined
      ? { ok: true, key: 'cleanup.feed.done', size: null, why: null }
      : { ok: true, key: 'cleanup.feed.freed', size: item.disk_freed, why: null };
  }
  if (kind === 'nothing') return { ok: true, key: 'cleanup.feed.nothing', size: null, why: null };
  return {
    ok: false,
    key: 'cleanup.feed.failed',
    size: null,
    why: reasonOf(item.result, item.detail ?? null),
  };
}

/**
 * Lista en vivo de la limpieza (0.4.1): cada paso terminado con su ✓ y lo que liberó de verdad.
 */
export function RunFeed({
  finished,
  nameOf,
}: {
  finished: readonly CleanItemDto[];
  /** Nombre de la regla de un paso terminado, en el idioma de la app. */
  nameOf: (item: CleanItemDto) => string;
}) {
  const { t, bytes } = useI18n();
  return (
    <>
      {finished.length > 0 && (
        <ol className="run-feed" aria-label={t('cleanup.feed.title')}>
          {finished.map((item) => {
            const line = feedLine(item);
            return (
              <li key={`${item.id}-${item.path}`} data-ok={line.ok}>
                <Icon name={line.ok ? 'ok' : 'warn'} />
                <span className="run-feed-name">
                  <UntrustedText value={nameOf(item)} />
                  <span className="run-feed-path">
                    <UntrustedText value={item.path} selectable />
                  </span>
                </span>
                <span className="run-feed-what">
                  {t(line.key, { size: line.size === null ? '' : bytes(line.size) })}
                  {line.why !== null && ` ${t(line.why)}`}
                </span>
              </li>
            );
          })}
        </ol>
      )}
    </>
  );
}
