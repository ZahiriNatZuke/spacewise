// «Buscar duplicados» sobre el análisis vivo (REQ-095, REQ-096). La búsqueda y el envío a la
// Papelera los hace el backend; aquí solo viajan el id del análisis, el de la búsqueda y los
// índices de grupos y copias.
import { useState } from 'react';

import { Loader } from '../../components/Loader';
import { ProgressBar } from '../../components/ProgressBar';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import type { DuplicateGroupDto, DuplicatesProgressEvent } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import {
  MAX_PER_ORDER,
  MIN_SIZES,
  canPick,
  copyKey,
  fileName,
  groupPicked,
  pickedBytes,
} from './duplicates-model';
import type { Duplicates } from './useDuplicates';
import './duplicates.css';

const PHASE: Record<DuplicatesProgressEvent['phase'], MessageKey> = {
  sizes: 'duplicates.phase.sizes',
  partial: 'duplicates.phase.partial',
  full: 'duplicates.phase.full',
};

/** Step of the progress announced to screen readers (REQ-046). */
const ANNOUNCE_STEP = 10;

const SKIPPED = ['cloud', 'system', 'hardlinks', 'reparse', 'excluded', 'unreadable'] as const;

export interface DuplicatesScreenProps {
  /** La búsqueda, que sigue viva al salir de la pantalla. */
  duplicates: Duplicates;
  /** Con el modo experto, también las copias de Datos del usuario (REQ-096). */
  expertOn: boolean;
}

export function DuplicatesScreen({ duplicates, expertOn }: DuplicatesScreenProps) {
  const { t, bytes, number } = useI18n();
  const { search, picked, sending, shown, minSize, elsewhere } = duplicates;
  const searching = search.status === 'searching';
  const phase = search.status === 'searching' ? (search.progress?.phase ?? 'sizes') : 'sizes';
  const total = search.status === 'searching' ? (search.progress?.files_total ?? 0) : 0;
  const announced =
    search.status === 'searching' && total > 0
      ? Math.floor(((search.progress?.files_done ?? 0) / total) * (100 / ANNOUNCE_STEP)) *
        ANNOUNCE_STEP
      : 0;
  const phaseText = t('duplicates.searching', { phase: t(PHASE[phase]) });
  // Lo que quedó fuera, sin los ceros.
  const skipped =
    search.status === 'done'
      ? SKIPPED.filter((why) => search.result.skipped[why] > 0).map((why) =>
          t(`duplicates.skippedWhy.${why}`, { count: number(search.result.skipped[why]) }),
        )
      : [];
  return (
    <section className="duplicates" aria-label={t('view.duplicatesTitle')}>
      <p className="duplicates-intro">{t('duplicates.intro')}</p>
      <div className="duplicates-controls">
        <label>
          {t('duplicates.minSize')}{' '}
          <select
            value={minSize}
            disabled={searching}
            onChange={(event) => duplicates.setMinSize(Number(event.target.value))}
          >
            {MIN_SIZES.map((size) => (
              <option key={size} value={size}>
                {bytes(size)}
              </option>
            ))}
          </select>
        </label>
        {searching || elsewhere ? (
          <button type="button" className="btn" onClick={duplicates.cancel}>
            {t('duplicates.cancel')}
          </button>
        ) : (
          <button
            type="button"
            className={search.status === 'done' ? 'btn' : 'btn btn-primary'}
            data-tour="dup-search"
            disabled={sending.status === 'working'}
            onClick={() => void duplicates.start()}
          >
            {t(search.status === 'done' ? 'duplicates.searchAgain' : 'duplicates.search')}
          </button>
        )}
      </div>
      {elsewhere && <p role="status">{t('duplicates.elsewhere')}</p>}

      {search.status === 'searching' && (
        <div className="duplicates-progress">
          <p aria-hidden="true">{phaseText}</p>
          <p role="status" className="visually-hidden">
            {announced > 0 ? `${phaseText} ${number(announced, 0)} %` : phaseText}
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
          {skipped.length > 0 && (
            <p className="duplicates-muted">
              {t('duplicates.skipped', { list: skipped.join(', ') })}
            </p>
          )}
          {search.result.groups_dropped > 0 && (
            <p className="duplicates-muted">
              {t('duplicates.dropped', { count: search.result.groups_dropped })}
            </p>
          )}
          <ol className="duplicates-groups">
            {search.result.groups.slice(0, shown).map((group, g) => (
              <li key={g}>
                <Group
                  // A new search starts with every group closed.
                  key={search.result.search_id}
                  group={group}
                  index={g}
                  duplicates={duplicates}
                  expertOn={expertOn}
                />
              </li>
            ))}
          </ol>
          {search.result.groups.length > shown && (
            <button type="button" className="btn" onClick={duplicates.showMore}>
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
                data-tour="dup-send"
                disabled={
                  picked.size === 0 || picked.size > MAX_PER_ORDER || sending.status === 'working'
                }
                onClick={() => void duplicates.send(search.result)}
              >
                {sending.status === 'working' ? t('duplicates.recycling') : t('duplicates.recycle')}
              </button>
              {sending.status === 'done' && (
                <p role="status">
                  {t('duplicates.recycled', {
                    count: sending.moved,
                    size: bytes(sending.bytes),
                  })}
                  {sending.leftAlone > 0 &&
                    ` ${t('duplicates.leftAlone', { count: sending.leftAlone })}`}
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
            </div>
          )}
        </>
      )}
    </section>
  );
}

/** One group of copies. They are only drawn while it is open (REQ-042). */
function Group({
  group,
  index: g,
  duplicates,
  expertOn,
}: {
  group: DuplicateGroupDto;
  index: number;
  duplicates: Duplicates;
  expertOn: boolean;
}) {
  const { t, bytes } = useI18n();
  const [open, setOpen] = useState(false);
  return (
    <details className="duplicates-group" onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary data-tour="dup-group">
        <b>
          <UntrustedText value={fileName(group.copies[0]?.path ?? '')} />
        </b>
        <span className="duplicates-muted">
          {t('duplicates.group', { count: group.copies.length, size: bytes(group.size) })}
        </span>
        <strong>{t('duplicates.frees', { size: bytes(group.recoverable) })}</strong>
      </summary>
      {open && <Copies group={group} index={g} duplicates={duplicates} expertOn={expertOn} />}
    </details>
  );
}

function Copies({
  group,
  index: g,
  duplicates,
  expertOn,
}: {
  group: DuplicateGroupDto;
  index: number;
  duplicates: Duplicates;
  expertOn: boolean;
}) {
  const { t, date } = useI18n();
  const { picked, removed, sending } = duplicates;
  const { staying } = groupPicked(group, g, picked, removed);
  return (
    <>
      <ul>
        {group.copies.map((copy, c) => {
          const key = copyKey(g, c);
          const isRemoved = removed.has(key);
          const enabled =
            sending.status !== 'working' &&
            canPick(group, g, c, picked, removed, expertOn, staying);
          return (
            <li key={key} data-removed={isRemoved ? 'true' : undefined}>
              <label>
                <input
                  type="checkbox"
                  data-tour="dup-check"
                  checked={picked.has(key)}
                  disabled={!enabled}
                  aria-label={t('duplicates.pick', { name: untrustedLabel(copy.path) })}
                  onChange={() => duplicates.toggle(key)}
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
              {isRemoved && <span className="duplicates-tag">{t('duplicates.removed')}</span>}
            </li>
          );
        })}
      </ul>
      <GroupFoot group={group} index={g} duplicates={duplicates} />
    </>
  );
}

/** Pie de un grupo abierto: cuántas copias se van, cuántas se quedan y cuánto libera. */
function GroupFoot({
  group,
  index,
  duplicates: { picked, removed },
}: {
  group: DuplicateGroupDto;
  index: number;
  duplicates: Duplicates;
}) {
  const { t, bytes, number } = useI18n();
  const { count, size, staying } = groupPicked(group, index, picked, removed);
  return (
    <p className="duplicates-group-foot">
      <span>
        {t('duplicates.groupPicked', {
          count: number(count),
          total: number(group.copies.length),
          staying: number(staying),
        })}
      </span>
      {count > 0 && <b>{t('duplicates.groupFrees', { size: bytes(size) })}</b>}
    </p>
  );
}
