import { useI18n } from '../../i18n';
import { UntrustedText } from '../../lib/UntrustedText';
import { RESULT_LABEL } from '../cleanup/cleanup-model';
import { DEST_LABEL, isDone, type HistoryEntry, type HistoryRun } from './history-model';
import { share, summarizeRun, type RunGroup } from './run-summary';

/** Qué se limpió y qué no en una limpieza: barras comparables, y dentro de cada una sus rutas. */
export function RunDetail({
  id,
  run,
  title,
  restoreHint,
}: {
  id: string;
  run: HistoryRun;
  title: (entry: HistoryEntry) => string;
  restoreHint: boolean;
}) {
  const { t, number } = useI18n();
  const { done, left, maxBytes } = summarizeRun(run);
  const list = (heading: string, groups: RunGroup[]) =>
    groups.length > 0 && (
      <section>
        <h3>
          {heading} <span className="num">{number(groups.length)}</span>
        </h3>
        <ul className="run-bars">
          {groups.map((group) => (
            <GroupBar key={group.key} group={group} max={maxBytes} title={title(group.entry)} />
          ))}
        </ul>
      </section>
    );
  return (
    <div className="history-detail" id={id}>
      {list(t('history.detail.done'), done)}
      {list(t('history.detail.left'), left)}
      {run.omitted > 0 && (
        <p className="history-note">{t('history.omitted', { count: number(run.omitted) })}</p>
      )}
      {restoreHint && <p className="history-note">{t('history.restoreHint')}</p>}
    </div>
  );
}

function GroupBar({ group, max, title }: { group: RunGroup; max: number; title: string }) {
  const { t, bytes, number } = useI18n();
  const done = group.items.some(isDone);
  const total = group.doneBytes + group.leftBytes;
  const notes = [
    done ? t(DEST_LABEL[group.destination]) : null,
    group.dryRun ? t('history.dryRun') : null,
    done && group.leftBytes > 0
      ? t('history.detail.stayed', { size: bytes(group.leftBytes) })
      : null,
    group.stayed > 0
      ? t(group.stayed === 1 ? 'history.fact.leftOne' : 'history.fact.left', {
          count: number(group.stayed),
        })
      : null,
    ...group.reasons.map((reason) => t(reason)),
  ].filter((note) => note !== null);
  return (
    <li>
      <details>
        <summary>
          <span className="run-name">
            <UntrustedText value={title} />
          </span>
          <span className="run-track" data-to={group.destination} aria-hidden="true">
            <i data-part="done" style={{ inlineSize: `${share(group.doneBytes, max)}%` }} />
            <i data-part="left" style={{ inlineSize: `${share(group.leftBytes, max)}%` }} />
          </span>
          <span className="run-size num">
            {total > 0 ? bytes(done ? group.doneBytes : group.leftBytes) : '—'}
          </span>
          <span className="run-note">{notes.join(' · ')}</span>
          <span className="run-count">
            {t(group.items.length === 1 ? 'history.detail.pathOne' : 'history.detail.paths', {
              count: number(group.items.length),
            })}
          </span>
        </summary>
        <ul className="history-items">
          {group.items.map((item, index) => (
            <li key={index}>
              <span className="history-path">
                {item.path !== null && <UntrustedText value={item.path} />}
              </span>
              <span className="num">{item.size > 0 ? bytes(item.size) : ''}</span>
              <span>
                {t(RESULT_LABEL[item.kind])}
                {item.reason !== null && ` (${t(item.reason)})`}
              </span>
              {item.untrustedAfter !== null && (
                <span role="alert" className="history-warn">
                  {t('cleanup.results.untrustedAfter', { reason: '' })}
                  <UntrustedText value={item.untrustedAfter} />
                </span>
              )}
            </li>
          ))}
        </ul>
      </details>
    </li>
  );
}
