import { useEffect, useMemo, useState } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import type { DriveDto, IpcApi, OplogRun, RecycleBinDto } from '../../ipc/types';
import { driveDisplayName } from '../../lib/drive-label';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { RESULT_LABEL } from '../cleanup/cleanup-model';
import { RULES, ruleName } from '../rule-name';
import {
  describeRuns,
  type Destination,
  type HistoryEntry,
  type HistoryRun,
} from './history-model';
import { UsageHistory, type FolderGoal } from './UsageHistory';
import './history.css';

/** Limpiezas que se piden cada vez. */
const PAGE = 20;
/** Nombres de limpieza que caben en la fila; el resto se cuenta. */
const MAX_NAMES = 4;

const DEST_LABEL: Record<Destination, MessageKey> = {
  recycle: 'history.dest.recycle',
  permanent: 'history.dest.permanent',
  tool: 'history.dest.tool',
  bin: 'history.dest.bin',
  cloud: 'history.dest.cloud',
  note: 'history.dest.note',
};

interface HistoryScreenProps {
  api: IpcApi;
  /** Disco elegido; sin él salen todos. */
  drive?: DriveDto | null;
  /** Su Papelera: `null` si no tiene, sin valor si aún no se sabe. */
  bin?: RecycleBinDto | null;
  /** Análisis vivo: pone nombre a reglas que la app no trae de serie. */
  scanId: number | null;
  /** Análisis que Explorar puede enseñar ahora, vivo o guardado. */
  mapId?: number | null;
  /** Hay una limpieza en marcha: el registro se lee cuando acabe. */
  cleaning?: boolean;
  onOpenFolder?: (goal: FolderGoal) => void;
}

/** Historial del disco elegido (REQ-025). Al cambiar de disco empieza de cero. */
export function HistoryScreen(props: HistoryScreenProps) {
  // Al acabar una limpieza se vuelve a leer desde el principio, ya con ella.
  const key = `${props.drive?.letter ?? ''}:${props.cleaning === true ? 'cleaning' : ''}`;
  return <HistoryView key={key} {...props} />;
}

function HistoryView({
  api,
  drive = null,
  bin,
  scanId,
  mapId = null,
  cleaning = false,
  onOpenFolder,
}: HistoryScreenProps) {
  const { t, lang, number } = useI18n();
  const letter = drive?.letter ?? null;
  const [runs, setRuns] = useState<readonly OplogRun[]>([]);
  const [offset, setOffset] = useState(0);
  /** Dónde empieza la página siguiente; `null` si no hay más. */
  const [next, setNext] = useState<number | null>(null);
  const [total, setTotal] = useState<number | null>(null);
  const [failed, setFailed] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [names, setNames] = useState<ReadonlyMap<string, { es: string; en: string }>>(new Map());

  useEffect(() => {
    let alive = true;
    api.getOplog(letter, offset, PAGE).then(
      (page) => {
        if (!alive) return;
        setRuns((before) => (offset === 0 ? page.runs : [...before, ...page.runs]));
        setTotal(page.total);
        setNext(page.next ?? null);
        setFailed(false);
      },
      () => {
        if (alive) setFailed(true);
      },
    );
    return () => {
      alive = false;
    };
  }, [api, letter, offset]);

  // Los nombres de las reglas salen del último análisis; sin él, de los nombres de serie.
  useEffect(() => {
    if (scanId === null) return;
    let alive = true;
    api.getRecommendations(scanId, 0, 500).then(
      (recommendations) => {
        if (!alive) return;
        const found = new Map<string, { es: string; en: string }>();
        for (const c of recommendations.items) {
          if (c.name_es !== undefined && c.name_en !== undefined) {
            found.set(c.rule_id, { es: c.name_es, en: c.name_en });
          }
        }
        setNames(found);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, scanId]);

  const rows = useMemo(() => describeRuns(runs), [runs]);

  const title = (entry: HistoryEntry): string => {
    if (entry.destination === 'bin') return t('history.what.bin');
    if (entry.destination === 'cloud') return t('history.what.cloud');
    if (entry.destination === 'note') return t('history.what.note');
    if (entry.ruleId === null) return t('history.unknownRule');
    const known = names.get(entry.ruleId);
    if (known !== undefined) return untrustedLabel(known[lang]);
    return RULES[entry.ruleId] === undefined
      ? t('history.unknownRule')
      : ruleName({ rule_id: entry.ruleId }, lang, t);
  };

  const exportLog = async () => {
    try {
      const done = await api.exportOplog();
      setMessage(
        done.exported ? t('history.exported', { lines: done.lines }) : t('history.exportCancelled'),
      );
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    }
  };
  const openBin = () => {
    setMessage(null);
    api.openRecycleBin().catch(() => setMessage(t('history.openBinFailed')));
  };
  const binEmpty = bin === null || bin?.items === 0;

  return (
    <div className="history">
      <header className="history-head">
        <div>
          <h1>
            {drive === null
              ? t('view.historyTitle')
              : t('history.title', { drive: untrustedLabel(driveDisplayName(drive)) })}
          </h1>
          <p className="subtitle">{t('view.historySubtitle')}</p>
        </div>
        <button type="button" onClick={() => void exportLog()}>
          {t('history.export')}
        </button>
      </header>
      {message !== null && (
        <p role="status" className="history-note">
          <UntrustedText value={message} />
        </p>
      )}
      <section className="history-block" aria-labelledby="history-cleanups">
        <h2 id="history-cleanups">{t('history.logHeading')}</h2>
        {failed && (
          <StateMessage
            kind={cleaning ? 'loading' : 'error'}
            title={t(cleaning ? 'history.cleaning' : 'history.error')}
          />
        )}
        {!failed && total === null && <StateMessage kind="loading" title={t('history.loading')} />}
        {total === 0 && (
          <StateMessage title={t('history.empty.title')} text={t('history.empty.text')} />
        )}
        {rows.length > 0 && (
          <ul className="history-runs">
            {rows.map((run) => (
              <RunRow
                key={run.key}
                run={run}
                title={title}
                onOpenBin={run.restorable && !binEmpty ? openBin : undefined}
              />
            ))}
          </ul>
        )}
        {next !== null && total !== null && (
          <button type="button" className="history-more" onClick={() => setOffset(next)}>
            {t('history.more', { count: number(total - runs.length) })}
          </button>
        )}
      </section>
      <UsageHistory api={api} letter={letter} mapId={mapId} onOpenFolder={onOpenFolder} />
    </div>
  );
}

function RunRow({
  run,
  title,
  onOpenBin,
}: {
  run: HistoryRun;
  title: (entry: HistoryEntry) => string;
  onOpenBin?: () => void;
}) {
  const { t, lang, bytes, number, date, dateTime } = useI18n();
  const [open, setOpen] = useState(false);
  const detailId = `history-run-${run.key}`;
  const when =
    run.time === null ? t('history.dayUnknown') : run.day ? date(run.time) : dateTime(run.time);

  const names = [
    ...new Set(
      run.entries.filter((e) => e.destination !== 'note' && e.destination !== 'bin').map(title),
    ),
  ];
  const shown = names.slice(0, MAX_NAMES);
  if (names.length > shown.length) {
    shown.push(t('history.moreNames', { count: number(names.length - shown.length) }));
  }
  const what = shown.length > 0 ? new Intl.ListFormat(lang).format(shown) : null;

  const facts = [
    run.dryRun ? t('history.dryRun') : null,
    run.recycledBytes > 0 ? t('history.fact.recycled', { size: bytes(run.recycledBytes) }) : null,
    run.permanentBytes > 0
      ? t('history.fact.permanent', { size: bytes(run.permanentBytes) })
      : null,
    run.toolBytes === null
      ? null
      : run.toolBytes > 0
        ? t('history.fact.toolSize', { size: bytes(run.toolBytes) })
        : t('history.fact.tool'),
    run.cloudBytes > 0 ? t('history.fact.cloud', { size: bytes(run.cloudBytes) }) : null,
    run.emptiedBin ? t('history.what.bin') : null,
    run.left > 0
      ? t(run.left === 1 ? 'history.fact.leftOne' : 'history.fact.left', {
          count: number(run.left),
        })
      : null,
  ].filter((fact) => fact !== null);

  return (
    <li className="history-run" data-open={open}>
      <div className="history-run-head">
        <div>
          <p className="history-when num">{when}</p>
          {what !== null && <p>{what}</p>}
          <p className="history-facts">{facts.join(' · ')}</p>
        </div>
        <div className="history-run-actions">
          {onOpenBin !== undefined && (
            <button type="button" onClick={onOpenBin}>
              {t('history.openBin')}
              <span className="visually-hidden">{` (${when})`}</span>
            </button>
          )}
          <button
            type="button"
            className="link-btn"
            aria-expanded={open}
            aria-controls={open ? detailId : undefined}
            onClick={() => setOpen(!open)}
          >
            {open ? t('history.hide') : t('history.show')}
            <span className="visually-hidden">{` (${when})`}</span>
          </button>
        </div>
      </div>
      {open && (
        <div className="history-detail" id={detailId}>
          {run.entries.map((entry) => (
            <section key={entry.key}>
              <h3>
                {title(entry)}
                <span>
                  {[
                    t(DEST_LABEL[entry.destination]),
                    entry.kind === 'partial'
                      ? t('history.partial')
                      : // «A la Papelera» ya dice que fue bien.
                        entry.movedBytes > 0
                        ? null
                        : t(RESULT_LABEL[entry.kind]),
                    entry.dryRun && !run.dryRun ? t('history.dryRun') : null,
                  ]
                    .filter((part) => part !== null)
                    .join(' · ')}
                </span>
              </h3>
              <ul className="history-items">
                {entry.items.map((item, index) => (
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
            </section>
          ))}
          {run.omitted > 0 && (
            <p className="history-note">{t('history.omitted', { count: number(run.omitted) })}</p>
          )}
          {onOpenBin !== undefined && <p className="history-note">{t('history.restoreHint')}</p>}
        </div>
      )}
    </li>
  );
}
