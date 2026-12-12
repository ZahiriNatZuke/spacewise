import { useEffect, useState } from 'react';

import { useI18n } from '../../i18n';
import {
  IpcError,
  type CandidateDto,
  type ElevatedReportDto,
  type IpcApi,
  type ProtectedZoneDto,
} from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { ruleName } from '../rule-name';
import { CandidateTable } from './CandidateTable';

interface ElevatedGroupProps {
  api: IpcApi;
  scanId: number;
  /** Candidatos `elevated` del análisis (el llamador ya comprobó que existe el ayudante). */
  items: readonly CandidateDto[];
  zones?: readonly ProtectedZoneDto[];
  /** Una regla terminó (hecho, a medias o nada que borrar): estos candidatos ya no se ofrecen. */
  onCleaned: (ids: readonly number[], bytes: number) => void;
  /** Hay (o ya no) un resultado a la vista: el grupo sigue montado mientras lo haya. */
  onReportChange?: (open: boolean) => void;
}

/** Candidatos que se limpian pero necesitan permisos de administrador (nunca marcados de entrada). */
export function ElevatedGroup({
  api,
  scanId,
  items,
  zones,
  onCleaned,
  onReportChange,
}: ElevatedGroupProps) {
  const { t, bytes, lang } = useI18n();
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [running, setRunning] = useState(false);
  const [report, setReport] = useState<ElevatedReportDto | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Los candidatos limpiados salen de la lista, pero el resultado aún necesita su nombre.
  const [names, setNames] = useState<ReadonlyMap<string, CandidateDto>>(new Map());
  useEffect(() => {
    onReportChange?.(report !== null);
  }, [onReportChange, report]);

  const chosen = items.filter((c) => selected.has(c.id));
  const chosenBytes = chosen.reduce((sum, c) => sum + c.freeable_bytes, 0);

  const toggle = (id: number) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const run = async () => {
    if (running || chosen.length === 0) return;
    setRunning(true);
    setNotice(null);
    setError(null);
    const ids = chosen.map((c) => c.id);
    try {
      const done = await api.runElevatedRules(scanId, ids);
      setNames(new Map(chosen.map((c) => [c.rule_id, c])));
      setReport(done);
      const finished = new Set(
        done.items
          .filter((i) => ['done', 'partial', 'nothing'].includes(i.result))
          .map((i) => i.rule_id),
      );
      const cleaned = chosen.filter((c) => finished.has(c.rule_id)).map((c) => c.id);
      setSelected(new Set());
      if (cleaned.length > 0) onCleaned(cleaned, done.freed_bytes);
    } catch (e) {
      if (e instanceof IpcError && e.code === 'Cancelled')
        setNotice(t('cleanup.elevated.cancelled'));
      else
        setError(
          t('cleanup.elevated.failedCall', { message: e instanceof Error ? e.message : String(e) }),
        );
    } finally {
      setRunning(false);
    }
  };

  const nameOf = (ruleId: string) => {
    const c = names.get(ruleId);
    return c === undefined ? ruleId : ruleName(c, lang, t);
  };

  return (
    <section className="cleanup-elevated" aria-labelledby="cleanup-elevated-title">
      <h2 id="cleanup-elevated-title">{t('cleanup.elevated.title')}</h2>
      <p>{t('cleanup.elevated.intro')}</p>
      {items.length > 0 && (
        <CandidateTable
          items={items}
          zones={zones}
          labelledBy="cleanup-elevated-title"
          renderSelect={(c) => (
            <input
              type="checkbox"
              className="chk"
              aria-label={t('cleanup.choose', { name: untrustedLabel(c.path) })}
              checked={selected.has(c.id)}
              disabled={running}
              onChange={() => toggle(c.id)}
            />
          )}
        />
      )}
      <p className="cleanup-dock-sum">
        {chosen.length > 0 &&
          t('cleanup.elevated.selected', { count: chosen.length, size: bytes(chosenBytes) })}
      </p>
      <button type="button" disabled={running || chosen.length === 0} onClick={() => void run()}>
        {running ? t('cleanup.elevated.working') : t('cleanup.elevated.button')}
      </button>
      <div aria-live="polite">
        {notice !== null && <p role="status">{notice}</p>}
        {error !== null && <p role="alert">{error}</p>}
        {report !== null && (
          <div className="cleanup-elevated-results">
            <h3>{t('cleanup.elevated.resultsTitle')}</h3>
            <p>{t('cleanup.elevated.freedTotal', { size: bytes(report.freed_bytes) })}</p>
            <ul>
              {report.items.map((r) => (
                <li key={r.rule_id} data-result={r.result}>
                  <strong>
                    <UntrustedText value={nameOf(r.rule_id)} />
                  </strong>
                  {': '}
                  {t(`cleanup.elevated.result.${r.result}`, { size: bytes(r.freed_bytes) })}{' '}
                  {t('cleanup.elevated.detail', {
                    deleted: r.deleted,
                    kept: r.kept,
                    failed: r.failed,
                  })}
                </li>
              ))}
            </ul>
            <button type="button" onClick={() => setReport(null)}>
              {t('cleanup.elevated.dismiss')}
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
