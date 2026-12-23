import { useEffect, useMemo, useRef, useState } from 'react';

import { StateMessage } from '../../components/StateMessage';
import { useI18n } from '../../i18n';
import type { DriveDto, IpcApi, OplogRun, RecycleBinDto } from '../../ipc/types';
import { driveDisplayName } from '../../lib/drive-label';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { RULES, ruleName } from '../rule-name';
import { describeRuns, type HistoryEntry, type HistoryRun } from './history-model';
import { pickLocalized } from '../../i18n/format';
import { ruleText } from '../rule-texts';
import { CleanupsChart } from './CleanupsChart';
import { RunDetail } from './RunDetail';
import { UsageHistory } from './UsageHistory';
import './history.css';

/** Limpiezas que se piden cada vez. */
const PAGE = 20;
/** Nombres de limpieza que caben en la fila; el resto se cuenta. */
const MAX_NAMES = 4;

interface HistoryScreenProps {
  api: IpcApi;
  /** Disco elegido; sin él salen todos. */
  drive?: DriveDto | null;
  /** Su Papelera: `null` si no tiene, sin valor si aún no se sabe. */
  bin?: RecycleBinDto | null;
  /** Análisis vivo: pone nombre a reglas que la app no trae de serie. */
  scanId: number | null;
  /** Hay una limpieza en marcha: el registro se lee cuando acabe. */
  cleaning?: boolean;
}

/** Historial del disco elegido (REQ-025). Al cambiar de disco empieza de cero. */
export function HistoryScreen(props: HistoryScreenProps) {
  // Al acabar una limpieza se vuelve a leer desde el principio, ya con ella.
  const key = `${props.drive?.letter ?? ''}:${props.cleaning === true ? 'cleaning' : ''}`;
  return <HistoryView key={key} {...props} />;
}

function HistoryView({ api, drive = null, bin, scanId, cleaning = false }: HistoryScreenProps) {
  const { t, lang, number } = useI18n();
  const letter = drive?.letter ?? null;
  const [runs, setRuns] = useState<readonly OplogRun[]>([]);
  const [offset, setOffset] = useState(0);
  /** Dónde empieza la página siguiente; `null` si no hay más. */
  const [next, setNext] = useState<number | null>(null);
  const [total, setTotal] = useState<number | null>(null);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  /** Nombres de las reglas que salen en las páginas leídas: no dependen de que haya análisis. */
  const [served, setServed] = useState<ReadonlyMap<string, { es: string; en: string }>>(new Map());
  const [names, setNames] = useState<ReadonlyMap<string, { es: string; en: string }>>(new Map());

  useEffect(() => {
    let alive = true;
    api.getOplog(letter, offset, PAGE).then(
      (page) => {
        if (!alive) return;
        setRuns((before) => (offset === 0 ? page.runs : [...before, ...page.runs]));
        setTotal(page.total);
        setServed((before) => {
          const all = new Map(before);
          for (const rule of page.rules)
            all.set(rule.rule_id, { es: rule.name_es, en: rule.name_en });
          return all;
        });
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
  }, [api, letter, offset, attempt]);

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

  const list = useRef<HTMLUListElement>(null);
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const toggle = (key: string) =>
    setOpened((now) => {
      const next = new Set(now);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  /** Desde el gráfico: abre esa limpieza, cierra las demás y la trae a la vista. */
  const show = (key: string) => {
    setOpened(new Set([key]));
    requestAnimationFrame(() => {
      const row = list.current?.querySelector<HTMLElement>(`[data-run="${CSS.escape(key)}"]`);
      row?.scrollIntoView?.({ block: 'nearest' });
      row?.querySelector<HTMLElement>('[aria-expanded]')?.focus({ preventScroll: true });
    });
  };

  const title = (entry: HistoryEntry): string => {
    if (entry.destination === 'bin') return t('history.what.bin');
    if (entry.destination === 'cloud') return t('history.what.cloud');
    if (entry.destination === 'note') return t('history.what.note');
    if (entry.ruleId === null) return t('history.unknownRule');
    const known = names.get(entry.ruleId) ?? served.get(entry.ruleId);
    const own = ruleText(entry.ruleId, lang, 'name');
    if (own !== undefined) return own;
    if (known !== undefined) return untrustedLabel(pickLocalized(known, lang));
    return RULES[entry.ruleId] === undefined
      ? t('history.unknownRule')
      : ruleName({ rule_id: entry.ruleId }, lang, t);
  };

  const exportLog = async () => {
    try {
      const done = await api.exportOplog();
      setMessage(
        done.exported ? t('history.exported', { count: done.lines }) : t('history.exportCancelled'),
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
        <div className="history-export">
          {message !== null && (
            <p role="status" className="history-note">
              <UntrustedText value={message} />
            </p>
          )}
          <button type="button" onClick={() => void exportLog()}>
            {t('history.export')}
          </button>
        </div>
      </header>
      <div className="history-cols">
        <section className="history-block" aria-labelledby="history-cleanups">
          <h2 id="history-cleanups">{t('history.logHeading')}</h2>
          {failed && (
            <StateMessage
              kind={cleaning ? 'loading' : 'error'}
              title={t(cleaning ? 'history.cleaning' : 'history.error')}
              action={
                cleaning
                  ? undefined
                  : {
                      label: t('state.retry'),
                      onClick: () => {
                        setFailed(false);
                        setAttempt((n) => n + 1);
                      },
                    }
              }
            />
          )}
          {!failed && total === null && (
            <StateMessage kind="loading" title={t('history.loading')} />
          )}
          {total === 0 && (
            <StateMessage title={t('history.empty.title')} text={t('history.empty.text')} />
          )}
          <CleanupsChart runs={rows} opened={opened} more={next !== null} onOpen={show} />
          {rows.length > 0 && (
            <ul className="history-runs" ref={list}>
              {rows.map((run) => (
                <RunRow
                  key={run.key}
                  run={run}
                  title={title}
                  open={opened.has(run.key)}
                  onToggle={() => toggle(run.key)}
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
        <div className="history-col">
          <UsageHistory api={api} letter={letter} />
        </div>
      </div>
    </div>
  );
}

function RunRow({
  run,
  title,
  open,
  onToggle,
  onOpenBin,
}: {
  run: HistoryRun;
  open: boolean;
  onToggle: () => void;
  title: (entry: HistoryEntry) => string;
  onOpenBin?: () => void;
}) {
  const { t, lang, bytes, number, date, dateTime } = useI18n();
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
    run.left > 0 ? t('history.fact.left', { count: run.left }) : null,
  ].filter((fact) => fact !== null);

  return (
    <li className="history-run" data-open={open} data-run={run.key}>
      <div className="history-run-head">
        <div>
          <p className="history-when num">{when}</p>
          {what !== null && <p>{what}</p>}
          <p className="history-facts">{facts.join(' · ')}</p>
        </div>
        <div className="history-run-actions">
          {onOpenBin !== undefined && (
            <button type="button" data-tour="history-bin" onClick={onOpenBin}>
              {t('history.openBin')}
              <span className="visually-hidden">{` (${when})`}</span>
            </button>
          )}
          <button
            type="button"
            className="link-btn"
            aria-expanded={open}
            aria-controls={open ? detailId : undefined}
            onClick={onToggle}
          >
            {open ? t('history.hide') : t('history.show')}
            <span className="visually-hidden">{` (${when})`}</span>
          </button>
        </div>
      </div>
      {open && (
        <RunDetail id={detailId} run={run} title={title} restoreHint={onOpenBin !== undefined} />
      )}
    </li>
  );
}
