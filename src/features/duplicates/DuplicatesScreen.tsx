// «Buscar duplicados» sobre el análisis vivo (REQ-095, REQ-096). La búsqueda y el envío a la
// Papelera los hace el backend; aquí solo viajan el id del análisis, el de la búsqueda y los
// índices de grupos y copias.
import { Loader } from '../../components/Loader';
import { ProgressBar } from '../../components/ProgressBar';
import { useEffect, useRef, useState } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import {
  IpcError,
  type DuplicatesDto,
  type DuplicatesProgressEvent,
  type IpcApi,
  type ManualReportDto,
} from '../../ipc/types';
import { isInRecycleBin } from '../cleanup/cleanup-model';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import {
  DEFAULT_MIN_SIZE,
  MAX_PER_ORDER,
  MIN_SIZES,
  canPick,
  copyKey,
  pickedBytes,
  selections,
  type CopyKey,
} from './duplicates-model';
import './duplicates.css';

/** Grupos que se pintan de cada vez. */
const PAGE = 100;

const PHASE: Record<DuplicatesProgressEvent['phase'], MessageKey> = {
  sizes: 'duplicates.phase.sizes',
  partial: 'duplicates.phase.partial',
  full: 'duplicates.phase.full',
};

type Search =
  | { status: 'idle' }
  | { status: 'searching'; progress: DuplicatesProgressEvent | null }
  | { status: 'done'; result: DuplicatesDto }
  | { status: 'error'; reason: string };

type Sending =
  | { status: 'idle' }
  | { status: 'working' }
  | { status: 'done'; moved: number; leftAlone: number; bytes: number }
  | { status: 'cancelled' }
  | { status: 'error'; reason: string };

const moved = (item: ManualReportDto['items'][number]) => isInRecycleBin(item.result);

export interface DuplicatesScreenProps {
  api: IpcApi;
  scanId: number;
  /** Con el modo experto, también las copias de Datos del usuario (REQ-096). */
  expertOn: boolean;
  onBack: () => void;
  /** Alguna copia se fue a la Papelera. */
  onMoved?: () => void;
}

export function DuplicatesScreen({
  api,
  scanId,
  expertOn,
  onBack,
  onMoved,
}: DuplicatesScreenProps) {
  const { t, bytes, number, date } = useI18n();
  const [minSize, setMinSize] = useState(DEFAULT_MIN_SIZE);
  const [search, setSearch] = useState<Search>({ status: 'idle' });
  const [picked, setPicked] = useState<ReadonlySet<CopyKey>>(() => new Set());
  const [removed, setRemoved] = useState<ReadonlySet<CopyKey>>(() => new Set());
  const [sending, setSending] = useState<Sending>({ status: 'idle' });
  const [shown, setShown] = useState(PAGE);
  const alive = useRef(true);
  useEffect(
    () => () => {
      alive.current = false;
    },
    [],
  );

  const start = async () => {
    setSearch({ status: 'searching', progress: null });
    setPicked(new Set());
    setRemoved(new Set());
    setSending({ status: 'idle' });
    setShown(PAGE);
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await api.onDuplicatesProgress((progress) => {
        if (alive.current && progress.scan_id === scanId) {
          setSearch((s) => (s.status === 'searching' ? { status: 'searching', progress } : s));
        }
      });
      const result = await api.findDuplicates(scanId, minSize);
      if (alive.current) setSearch({ status: 'done', result });
    } catch (e) {
      if (alive.current) {
        setSearch({ status: 'error', reason: e instanceof IpcError ? e.message : '' });
      }
    } finally {
      unlisten?.();
    }
  };

  const cancel = () => {
    api.cancelDuplicates().catch(() => undefined);
  };

  const send = async (result: DuplicatesDto) => {
    const order = selections(picked);
    setSending({ status: 'working' });
    try {
      const report = await api.recycleDuplicates(scanId, result.search_id, order);
      if (!alive.current) return;
      const byNode = new Map<number, CopyKey>();
      for (const { group, copies } of order) {
        for (const c of copies) {
          const copy = result.groups[group]?.copies[c];
          if (copy !== undefined) byNode.set(copy.node_id, copyKey(group, c));
        }
      }
      const gone = report.items.filter(moved);
      if (gone.length > 0) onMoved?.();
      setRemoved((prev) => {
        const next = new Set(prev);
        for (const item of gone) {
          const key = byNode.get(item.node_id);
          if (key !== undefined) next.add(key);
        }
        return next;
      });
      setPicked(new Set());
      setSending({
        status: 'done',
        moved: gone.length,
        leftAlone: report.items.length - gone.length,
        bytes: report.moved_to_recycle_bin_bytes,
      });
    } catch (e) {
      if (!alive.current) return;
      if (e instanceof IpcError && e.code === 'Cancelled') setSending({ status: 'cancelled' });
      else setSending({ status: 'error', reason: e instanceof IpcError ? e.message : '' });
    }
  };

  const toggle = (key: CopyKey) => {
    setPicked((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const searching = search.status === 'searching';
  return (
    <section className="duplicates" aria-labelledby="duplicates-heading">
      <div className="duplicates-head">
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          onClick={onBack}
          disabled={searching}
        >
          {t('duplicates.back')}
        </button>
        <h2 id="duplicates-heading">{t('duplicates.heading')}</h2>
      </div>
      <p className="duplicates-intro">{t('duplicates.intro')}</p>
      <div className="duplicates-controls">
        <label>
          {t('duplicates.minSize')}{' '}
          <select
            value={minSize}
            disabled={searching}
            onChange={(event) => setMinSize(Number(event.target.value))}
          >
            {MIN_SIZES.map((size) => (
              <option key={size} value={size}>
                {bytes(size)}
              </option>
            ))}
          </select>
        </label>
        {searching ? (
          <button type="button" className="btn" onClick={cancel}>
            {t('duplicates.cancel')}
          </button>
        ) : (
          <button type="button" className="btn btn-primary" onClick={() => void start()}>
            {t('duplicates.search')}
          </button>
        )}
      </div>

      {search.status === 'searching' && (
        <div className="duplicates-progress" role="status">
          <p>
            {t('duplicates.searching', {
              phase: t(PHASE[search.progress?.phase ?? 'sizes']),
            })}
          </p>
          {(search.progress === null || search.progress.files_total === 0) && <Loader />}
          {search.progress !== null && search.progress.files_total > 0 && (
            <>
              <ProgressBar
                label={t('duplicates.progressLabel')}
                done={search.progress.files_done}
                total={search.progress.files_total}
              />
              <p className="duplicates-muted">
                {t('duplicates.progress', {
                  done: number(search.progress.files_done),
                  total: number(search.progress.files_total),
                  size: bytes(search.progress.bytes_done),
                })}
              </p>
            </>
          )}
        </div>
      )}
      {search.status === 'error' && (
        <p role="alert" className="duplicates-error">
          <UntrustedText value={t('duplicates.error', { reason: search.reason })} />
        </p>
      )}

      {search.status === 'done' && (
        <>
          {search.result.cancelled && <p role="status">{t('duplicates.cancelled')}</p>}
          {search.result.groups.length === 0 ? (
            <StateMessage title={t('duplicates.none')} />
          ) : (
            <p className="duplicates-summary">
              {t('duplicates.summary', {
                groups: number(search.result.groups.length),
                size: bytes(search.result.recoverable),
              })}
            </p>
          )}
          <p className="duplicates-muted">
            {t('duplicates.skipped', {
              cloud: number(search.result.skipped.cloud),
              system: number(search.result.skipped.system),
              hardlinks: number(search.result.skipped.hardlinks),
              reparse: number(search.result.skipped.reparse),
              excluded: number(search.result.skipped.excluded),
              unreadable: number(search.result.skipped.unreadable),
            })}
          </p>
          {search.result.groups_dropped > 0 && (
            <p className="duplicates-muted">
              {t('duplicates.dropped', { count: number(search.result.groups_dropped) })}
            </p>
          )}
          {search.result.groups.length > 0 && (
            <p className="duplicates-muted">{t('duplicates.keepOne')}</p>
          )}
          <ol className="duplicates-groups">
            {search.result.groups.slice(0, shown).map((group, g) => (
              <li key={g} className="duplicates-group">
                <h3>
                  {t('duplicates.group', {
                    count: number(group.copies.length),
                    size: bytes(group.size),
                    recoverable: bytes(group.recoverable),
                  })}
                </h3>
                <ul>
                  {group.copies.map((copy, c) => {
                    const key = copyKey(g, c);
                    const isRemoved = removed.has(key);
                    const enabled =
                      sending.status !== 'working' &&
                      canPick(group, g, c, picked, removed, expertOn);
                    return (
                      <li key={key} data-removed={isRemoved ? 'true' : undefined}>
                        <label>
                          <input
                            type="checkbox"
                            checked={picked.has(key)}
                            disabled={!enabled}
                            aria-label={t('duplicates.pick', { name: untrustedLabel(copy.path) })}
                            onChange={() => toggle(key)}
                          />
                          <span className="duplicates-path">
                            <UntrustedText value={copy.path} />
                          </span>
                        </label>
                        <span className="duplicates-muted">
                          {t('duplicates.modified', { date: date(copy.modified_ms) })}
                        </span>
                        {copy.tier === 'user_data' && (
                          <span className="duplicates-tag">
                            {t('duplicates.personal')}
                            {!expertOn && ` · ${t('duplicates.needsExpert')}`}
                          </span>
                        )}
                        {isRemoved && (
                          <span className="duplicates-tag">{t('duplicates.removed')}</span>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </li>
            ))}
          </ol>
          {search.result.groups.length > shown && (
            <button type="button" className="btn" onClick={() => setShown((n) => n + PAGE)}>
              {t('duplicates.showMore')}
            </button>
          )}
          {search.result.groups.length > 0 && (
            <div className="duplicates-footer">
              <p>
                {t('duplicates.selected', {
                  count: number(picked.size),
                  size: bytes(pickedBytes(search.result.groups, picked)),
                })}
              </p>
              {picked.size > MAX_PER_ORDER && <p role="alert">{t('duplicates.tooMany')}</p>}
              <button
                type="button"
                className="btn-primary"
                disabled={
                  picked.size === 0 || picked.size > MAX_PER_ORDER || sending.status === 'working'
                }
                onClick={() => void send(search.result)}
              >
                {sending.status === 'working' ? t('duplicates.recycling') : t('duplicates.recycle')}
              </button>
            </div>
          )}
          {sending.status === 'done' && (
            <p role="status">
              {t('duplicates.recycled', {
                count: number(sending.moved),
                size: bytes(sending.bytes),
              })}
              {sending.leftAlone > 0 &&
                ` ${t('duplicates.leftAlone', { count: number(sending.leftAlone) })}`}
            </p>
          )}
          {sending.status === 'cancelled' && (
            <p role="status">{t('duplicates.recycleCancelled')}</p>
          )}
          {sending.status === 'error' && (
            <p role="alert" className="duplicates-error">
              <UntrustedText value={t('duplicates.recycleError', { reason: sending.reason })} />
            </p>
          )}
        </>
      )}
    </section>
  );
}
