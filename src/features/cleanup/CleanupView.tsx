import { useCallback, useEffect, useMemo, useState } from 'react';

import { useI18n } from '../../i18n';
import type { CleanReportDto, IpcApi, PreviewDto } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { ruleLoses, ruleName } from '../rule-name';
import { copyText, defaultSelection, isExecutable, type CleanupCandidate } from './cleanup-model';
import { OplogPanel } from './OplogPanel';
import { PreviewDialog } from './PreviewDialog';
import { ResultsPanel } from './ResultsPanel';
import './cleanup.css';

const PAGE = 500;

interface CleanupViewProps {
  api: IpcApi;
  /** Escaneo del que salen las recomendaciones; `null` si todavía no hay ninguno. */
  scanId: number | null;
}

function CopyButton({ text }: { text: string }) {
  const { t } = useI18n();
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  return (
    <>
      <button
        type="button"
        onClick={() => void copyText(text).then((ok) => setState(ok ? 'copied' : 'failed'))}
      >
        {t('cleanup.copy')}
      </button>
      {state !== 'idle' && (
        <span role="status">{t(state === 'copied' ? 'cleanup.copied' : 'cleanup.copyFailed')}</span>
      )}
    </>
  );
}

function SettingsButton({ api, id }: { api: IpcApi; id: number }) {
  const { t } = useI18n();
  const [error, setError] = useState<string | null>(null);
  return (
    <>
      <button
        type="button"
        onClick={() => {
          setError(null);
          void (async () => {
            try {
              await api.openSettings(id);
            } catch (e) {
              setError(e instanceof Error ? e.message : String(e));
            }
          })();
        }}
      >
        {t('cleanup.openSettings')}
      </button>
      {error !== null && <span role="alert">{error}</span>}
    </>
  );
}

export function CleanupView({ api, scanId }: CleanupViewProps) {
  const { t, lang, bytes } = useI18n();
  const [items, setItems] = useState<CleanupCandidate[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [preview, setPreview] = useState<PreviewDto | null>(null);
  const [report, setReport] = useState<CleanReportDto | null>(null);
  const [showLog, setShowLog] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    if (scanId === null) return;
    let alive = true;
    const load = async () => {
      const all: CleanupCandidate[] = [];
      for (;;) {
        const page = await api.getRecommendations(scanId, all.length, PAGE);
        all.push(...page.items);
        if (page.items.length === 0 || all.length >= page.total) break;
      }
      return all;
    };
    load().then(
      (all) => {
        if (!alive) return;
        setItems(all);
        setSelected(defaultSelection(all));
        setFailed(false);
      },
      () => {
        if (alive) setFailed(true);
      },
    );
    return () => {
      alive = false;
    };
  }, [api, scanId, reloadKey]);

  const byId = useMemo(() => new Map((items ?? []).map((c) => [c.id, c])), [items]);
  const chosen = (items ?? []).filter((c) => selected.has(c.id) && isExecutable(c));
  const chosenBytes = chosen.reduce((sum, c) => sum + c.freeable_bytes, 0);

  const toggle = (id: number) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const openPreview = useCallback(async () => {
    if (scanId === null || chosen.length === 0) return;
    setError(null);
    try {
      setPreview(
        await api.buildPreview(
          scanId,
          chosen.map((c) => c.id),
        ),
      );
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    // `chosen` se recalcula en cada pintado; solo importa su contenido al pulsar.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, scanId, items, selected]);

  if (scanId === null) return <p>{t('cleanup.noScan')}</p>;

  if (report !== null) {
    return (
      <ResultsPanel
        api={api}
        report={report}
        onBack={() => {
          setReport(null);
          setReloadKey((n) => n + 1);
        }}
      />
    );
  }

  return (
    <div className="cleanup">
      {failed && <p role="alert">{t('cleanup.error')}</p>}
      {items === null && !failed && <p>{t('cleanup.loading')}</p>}
      {items !== null && items.length === 0 && <p>{t('cleanup.empty')}</p>}
      {items !== null && items.length > 0 && (
        <>
          <ul className="plain-list candidate-list">
            {items.map((c) => (
              <li key={c.id} className="candidate" data-actionability={c.actionability.kind}>
                {isExecutable(c) && (
                  <input
                    type="checkbox"
                    aria-label={t('cleanup.choose', { name: untrustedLabel(c.path) })}
                    checked={selected.has(c.id)}
                    onChange={() => toggle(c.id)}
                  />
                )}
                <strong>
                  <UntrustedText value={ruleName(c, lang, t)} />
                </strong>{' '}
                <UntrustedText value={c.path} /> <span>{bytes(c.freeable_bytes)}</span>{' '}
                <span className="risk" data-risk={c.risk}>
                  {t(`cleanup.risk.${c.risk}`)}
                </span>
                {c.regenerates && <span> {t('cleanup.regenerates')}</span>}
                <p className="candidate-loses">
                  {t('cleanup.loses')}
                  {':'}{' '}
                  {(() => {
                    const loses = ruleLoses(c, lang, t);
                    return loses === null ? (
                      t('summary.losesUnknown')
                    ) : (
                      <UntrustedText value={loses} />
                    );
                  })()}
                </p>
                {c.has_settings_action && <SettingsButton api={api} id={c.id} />}
                {c.actionability.kind === 'guide' && (
                  <div>
                    <p>{t('cleanup.guideTitle')}</p>
                    {c.guide_text !== undefined ? (
                      <>
                        <UntrustedText value={c.guide_text} /> <CopyButton text={c.guide_text} />
                      </>
                    ) : (
                      <p>{t('cleanup.guideMissing')}</p>
                    )}
                  </div>
                )}
                {c.actionability.kind === 'informative' && (
                  <div>
                    <p>{t(`cleanup.informative.${c.actionability.reason ?? 'dangerous'}`)}</p>
                    {c.official_action !== undefined && (
                      <p>
                        {t('cleanup.official')}
                        {':'} <UntrustedText value={c.official_action} />{' '}
                        <CopyButton text={c.official_action} />
                      </p>
                    )}
                  </div>
                )}
              </li>
            ))}
          </ul>
          {chosen.length > 0 && (
            <p>{t('cleanup.selected', { count: chosen.length, size: bytes(chosenBytes) })}</p>
          )}
          {error !== null && <p role="alert">{error}</p>}
          <button
            type="button"
            className="primary"
            disabled={chosen.length === 0}
            onClick={() => void openPreview()}
          >
            {t('cleanup.previewButton')}
          </button>
        </>
      )}
      <button type="button" onClick={() => setShowLog((v) => !v)}>
        {showLog ? t('cleanup.oplog.close') : t('cleanup.oplog.open')}
      </button>
      {showLog && <OplogPanel api={api} />}
      {preview !== null && (
        <PreviewDialog
          api={api}
          preview={preview}
          candidates={byId}
          onClose={() => setPreview(null)}
          onDone={(done) => {
            setPreview(null);
            setReport(done);
          }}
        />
      )}
    </div>
  );
}
