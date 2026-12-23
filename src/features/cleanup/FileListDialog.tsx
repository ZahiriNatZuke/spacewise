import { useEffect, useId, useRef, useState } from 'react';

import { ModalDialog } from '../../components/ModalDialog';
import { useI18n, type MessageKey } from '../../i18n';
import type { IpcApi, PlanFileDto, PlanFilesPage, PreviewItemDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { useWhen } from './parts';

const PAGE = 200;
/** Espera tras la última tecla: con 200.000 archivos no se busca en cada pulsación. */
const TYPING_MS = 200;

const WHY: Record<NonNullable<PlanFileDto['why']>, MessageKey> = {
  protected: 'cleanup.files.why.protected',
  excluded: 'cleanup.files.why.excluded',
  recent: 'cleanup.files.why.recent',
  cloud: 'cleanup.files.why.cloud',
  unreadable: 'cleanup.files.why.unreadable',
  shared: 'cleanup.files.why.shared',
  same_file: 'cleanup.files.why.same_file',
};

interface Found {
  key: string;
  page: PlanFilesPage | null;
  items: readonly PlanFileDto[];
}

/** Los archivos de una fila de la confirmación, carpeta a carpeta, con buscador (REQ-008). */
export function FileListDialog({
  api,
  planId,
  name,
  items,
  onClose,
}: {
  api: IpcApi;
  planId: string;
  name: string;
  /** Carpetas de la fila, de mayor a menor. */
  items: readonly PreviewItemDto[];
  onClose: () => void;
}) {
  const { t, bytes, number } = useI18n();
  const when = useWhen();
  const selectId = useId();
  const [itemId, setItemId] = useState(items[0]!.id);
  const [text, setText] = useState('');
  const [query, setQuery] = useState('');
  const [found, setFound] = useState<Found | null>(null);
  const [error, setError] = useState<string | null>(null);
  const key = `${itemId}:${query}`;
  const now = useRef(key);

  useEffect(() => {
    const timer = setTimeout(() => setQuery(text.trim()), TYPING_MS);
    return () => clearTimeout(timer);
  }, [text]);

  useEffect(() => {
    now.current = key;
    api.getPlanFiles(planId, itemId, query, 0, PAGE).then(
      (page) => {
        if (now.current !== key) return;
        setFound({ key, page, items: page.items });
        setError(null);
      },
      (e: unknown) => {
        if (now.current === key) setError(e instanceof Error ? e.message : String(e));
      },
    );
  }, [api, planId, itemId, query, key]);

  const more = () => {
    if (found === null) return;
    api.getPlanFiles(planId, itemId, query, found.items.length, PAGE).then(
      (page) => {
        if (now.current === key) setFound({ key, page, items: [...found.items, ...page.items] });
      },
      (e: unknown) => setError(e instanceof Error ? e.message : String(e)),
    );
  };

  const page = found?.page ?? null;
  // Los seguidos de una misma carpeta van bajo su nombre.
  const folders: { folder: string; files: PlanFileDto[] }[] = [];
  for (const file of found?.items ?? []) {
    const last = folders.at(-1);
    if (last?.folder === file.folder) last.files.push(file);
    else folders.push({ folder: file.folder, files: [file] });
  }

  return (
    <ModalDialog
      title={t('cleanup.files.title', { name: untrustedLabel(name) })}
      step={page === null ? undefined : t('cleanup.files.when', { when: when(page.scanned_at_ms) })}
      onDismiss={onClose}
      actions={
        <button type="button" onClick={onClose}>
          {t('cleanup.close')}
        </button>
      }
    >
      <div className="clean-files-tools">
        <label>
          {t('cleanup.files.search')}
          <input type="search" value={text} onChange={(event) => setText(event.target.value)} />
        </label>
        {items.length > 1 && (
          <label htmlFor={selectId}>
            {t('cleanup.files.folder')}
            <select
              id={selectId}
              value={itemId}
              onChange={(event) => setItemId(Number(event.target.value))}
            >
              {items.map((item) => (
                <option key={item.id} value={item.id}>
                  {`${untrustedLabel(item.path)} (${bytes(item.size_on_disk)})`}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      {error !== null && <p role="alert">{t('cleanup.files.error', { error })}</p>}
      {page !== null && (
        <p role="status" className="clean-files-sum">
          {query === ''
            ? t('cleanup.files.sum', { count: page.total, size: bytes(page.bytes) })
            : t('cleanup.files.matched', {
                count: number(page.matched),
                total: number(page.total),
                size: bytes(page.matched_bytes),
              })}
          {page.unreadable > 0 && ` ${t('cleanup.files.unreadable', { count: page.unreadable })}`}
        </p>
      )}
      {page === null && error === null && <p role="status">{t('cleanup.files.loading')}</p>}
      <div className="clean-files">
        {folders.map(({ folder, files }, index) => (
          <section key={`${index}:${folder}`}>
            <h3>
              {folder === '' ? (
                t('cleanup.files.root')
              ) : (
                <UntrustedText value={folder} selectable />
              )}
            </h3>
            <ul>
              {files.map((file, at) => (
                <li key={`${at}:${file.name}`}>
                  <UntrustedText value={file.dir ? `${file.name}\\` : file.name} selectable />
                  {file.why !== undefined && <small>{t(WHY[file.why])}</small>}
                  <span className="num">{bytes(file.bytes)}</span>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
      {page !== null && found?.key === key && found.items.length < page.matched && (
        <button type="button" onClick={more}>
          {t('cleanup.files.more', { count: number(page.matched - found.items.length) })}
        </button>
      )}
    </ModalDialog>
  );
}
