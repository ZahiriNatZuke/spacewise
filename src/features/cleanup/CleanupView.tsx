import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { useI18n } from '../../i18n';
import type {
  CleanReportDto,
  DisabledRuleDto,
  DriveDto,
  IpcApi,
  PreviewDto,
  ProtectedZoneDto,
} from '../../ipc/types';
import { StateMessage } from '../../components/StateMessage';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { CandidateTable } from './CandidateTable';
import {
  cleanedCandidateIds,
  copyText,
  defaultSelection,
  isExecutable,
  type CleanupCandidate,
} from './cleanup-model';
import { ElevatedGroup } from './ElevatedGroup';
import { MissingFolders } from './MissingFolders';
import { ResultsPanel } from './ResultsPanel';
import { ReviewScreen } from './ReviewScreen';
import './cleanup.css';

const PAGE = 500;

interface CleanupViewProps {
  api: IpcApi;
  /** Escaneo del que salen las recomendaciones; `null` si todavía no hay ninguno. */
  scanId: number | null;
  /** Disco del escaneo, para el panel «Se liberarán»; `null` o ausente si no se conoce. */
  drive?: DriveDto | null;
  /** Avisa al shell de que se entra o se sale de «Revisar limpieza» (esa pantalla trae su título). */
  onReviewChange?: (reviewing: boolean) => void;
  /** Candidatos añadidos desde Explorar: se marcan además de la selección por defecto. */
  queued?: readonly number[];
  /** Candidato que se muestra desplegado y a la vista al entrar. */
  focusId?: number | null;
  /** Avisa de que la fila pedida ya se mostró. */
  onFocusHandled?: () => void;
  /** Selección hecha en el Resumen: se carga marcada y se abre directamente la revisión. */
  reviewIds?: readonly number[] | null;
  /** Avisa de que la revisión pedida desde el Resumen ya se abrió. */
  onReviewHandled?: () => void;
  /** Vuelve al Resumen cuando la revisión se abrió desde allí. */
  onBackToSummary?: () => void;
  /** Candidatos ya limpiados sobre este análisis: no se vuelven a ofrecer. */
  hiddenIds?: readonly number[];
  /** Una limpieza real terminó: estos candidatos quedaron hechos y se liberó tanto espacio. */
  onCleaned?: (ids: readonly number[], bytes: number) => void;
  /** El espacio libre del disco cambió (por ejemplo, al vaciar la Papelera). */
  onSpaceChanged?: () => void;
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

export function CleanupView({
  api,
  scanId,
  drive = null,
  onReviewChange,
  queued = [],
  focusId = null,
  onFocusHandled,
  reviewIds = null,
  onBackToSummary,
  onReviewHandled,
  hiddenIds,
  onCleaned,
  onSpaceChanged,
}: CleanupViewProps) {
  const { t, bytes } = useI18n();
  const [loaded, setLoaded] = useState<CleanupCandidate[] | null>(null);
  // Lo ya limpiado sobre este análisis no se vuelve a ofrecer (seguiría en la lista hasta reanalizar).
  const items = useMemo(() => {
    if (loaded === null || hiddenIds === undefined || hiddenIds.length === 0) return loaded;
    const hidden = new Set(hiddenIds);
    return loaded.filter((c) => !hidden.has(c.id));
  }, [loaded, hiddenIds]);
  const [failed, setFailed] = useState(false);
  const [disabled, setDisabled] = useState<readonly DisabledRuleDto[]>([]);
  const [zones, setZones] = useState<readonly ProtectedZoneDto[]>([]);
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [preview, setPreview] = useState<PreviewDto | null>(null);
  const [report, setReport] = useState<CleanReportDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [elevatedReport, setElevatedReport] = useState(false);
  const [elevationOn, setElevationOn] = useState(false);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const backFromReview = useRef(false);
  /** La revisión se abrió desde el Resumen: «Volver» lleva allí. */
  const fromSummary = useRef(false);
  const reviewing = preview !== null && report === null;

  useEffect(() => {
    onReviewChange?.(reviewing);
  }, [onReviewChange, reviewing]);

  useEffect(() => () => onReviewChange?.(false), [onReviewChange]);

  // Al volver de la revisión, el foco vuelve al botón que la abrió.
  useEffect(() => {
    if (preview === null && backFromReview.current) {
      backFromReview.current = false;
      reviewButton.current?.focus();
    }
  }, [preview]);

  useEffect(() => {
    let alive = true;
    api.elevationAvailable().then(
      (ok) => alive && setElevationOn(ok),
      () => alive && setElevationOn(false),
    );
    return () => {
      alive = false;
    };
  }, [api]);

  useEffect(() => {
    if (scanId === null) return;
    let alive = true;
    const load = async () => {
      const all: CleanupCandidate[] = [];
      let off: readonly DisabledRuleDto[] = [];
      let protectedZones: readonly ProtectedZoneDto[] = [];
      for (;;) {
        const page = await api.getRecommendations(scanId, all.length, PAGE);
        if (all.length === 0) {
          off = page.disabled;
          protectedZones = page.protected_zones ?? [];
        }
        all.push(...page.items);
        if (page.items.length === 0 || all.length >= page.total) break;
      }
      return { all, off, protectedZones };
    };
    load().then(
      ({ all, off, protectedZones }) => {
        if (!alive) return;
        const hidden = new Set(hiddenIds ?? []);
        const visible = all.filter((c) => !hidden.has(c.id));
        setZones(protectedZones);
        setLoaded(all);
        setDisabled(off);
        const start = defaultSelection(visible);
        for (const c of visible) if (queued.includes(c.id) && isExecutable(c)) start.add(c.id);
        if (reviewIds !== null) {
          // Viene del Resumen: lo que se marcó allí es la selección, y se abre la revisión sin más pasos.
          const ids = visible
            .filter((c) => reviewIds.includes(c.id) && isExecutable(c))
            .map((c) => c.id);
          setSelected(new Set(ids));
          fromSummary.current = true;
          onReviewHandled?.();
          if (ids.length > 0) {
            api.buildPreview(scanId, ids).then(
              (built) => alive && setPreview(built),
              (e: unknown) => alive && setError(e instanceof Error ? e.message : String(e)),
            );
          }
        } else {
          setSelected(start);
        }
        setFailed(false);
      },
      () => {
        if (alive) setFailed(true);
      },
    );
    return () => {
      alive = false;
    };
    // `queued` solo se lee al cargar: cambia desde Explorar, que no está montado a la vez.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, scanId, reloadKey]);

  // Al llegar desde Explorar, la fila pedida queda a la vista (la tabla ya la trae desplegada).
  useEffect(() => {
    if (items === null || focusId === null) return;
    document.querySelector(`[data-cand-id="${focusId}"]`)?.scrollIntoView?.({ block: 'center' });
    onFocusHandled?.();
  }, [items, focusId, onFocusHandled]);

  // Con ayudante, los `elevated` van en su grupo; sin él, se ven como los informativos de administrador.
  const elevatedItems = useMemo(
    () => (elevationOn ? (items ?? []).filter((c) => c.actionability.kind === 'elevated') : []),
    [items, elevationOn],
  );
  const tableItems = useMemo(
    () =>
      elevationOn
        ? (items ?? []).filter((c) => c.actionability.kind !== 'elevated')
        : (items ?? []),
    [items, elevationOn],
  );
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

  if (scanId === null) return <StateMessage title={t('cleanup.noScan')} />;

  if (report !== null) {
    return (
      <ResultsPanel
        api={api}
        report={report}
        onBack={() => {
          setReport(null);
          setReloadKey((n) => n + 1);
        }}
        onSummary={
          onBackToSummary === undefined
            ? undefined
            : () => {
                setReport(null);
                setReloadKey((n) => n + 1);
                onBackToSummary();
              }
        }
        onSpaceChanged={onSpaceChanged}
      />
    );
  }

  if (preview !== null) {
    return (
      <ReviewScreen
        api={api}
        preview={preview}
        candidates={byId}
        drive={drive}
        scanId={scanId}
        backTo={fromSummary.current ? 'summary' : 'list'}
        onBack={() => {
          setPreview(null);
          if (fromSummary.current) {
            fromSummary.current = false;
            onBackToSummary?.();
            return;
          }
          backFromReview.current = true;
        }}
        onDone={(done) => {
          setPreview(null);
          setReport(done);
          const ids = cleanedCandidateIds(loaded ?? [], done);
          if (!done.dry_run) onCleaned?.(ids, done.freed_bytes + done.moved_to_recycle_bin_bytes);
        }}
      />
    );
  }

  const renderSelect = (c: CleanupCandidate) =>
    isExecutable(c) ? (
      <input
        type="checkbox"
        className="chk"
        aria-label={t('cleanup.choose', { name: untrustedLabel(c.path) })}
        checked={selected.has(c.id)}
        onChange={() => toggle(c.id)}
      />
    ) : null;

  const renderDetail = (c: CleanupCandidate) => (
    <>
      {c.actionability.kind === 'guide' && (
        <div className="cand-extra">
          <p>{t('cleanup.guideTitle')}</p>
          {c.guide_text !== undefined ? (
            <div className="cand-cmd">
              <code>
                <UntrustedText value={c.guide_text} />
              </code>
              <CopyButton text={c.guide_text} />
            </div>
          ) : (
            <p>{t('cleanup.guideMissing')}</p>
          )}
        </div>
      )}
      {c.actionability.kind === 'elevated' && (
        <div className="cand-extra">
          <p>{t('cleanup.elevated.unavailable')}</p>
          {c.official_action !== undefined && (
            <div className="cand-cmd">
              <span>
                {t('cleanup.official')}
                {':'} <UntrustedText value={c.official_action} />
              </span>
              <CopyButton text={c.official_action} />
            </div>
          )}
        </div>
      )}
      {c.actionability.kind === 'informative' && (
        <div className="cand-extra">
          <p>{t(`cleanup.informative.${c.actionability.reason ?? 'dangerous'}`)}</p>
          {c.official_action !== undefined && (
            <div className="cand-cmd">
              <span>
                {t('cleanup.official')}
                {':'} <UntrustedText value={c.official_action} />
              </span>
              <CopyButton text={c.official_action} />
            </div>
          )}
        </div>
      )}
      {c.has_settings_action && (
        <div className="cand-extra">
          <SettingsButton api={api} id={c.id} />
        </div>
      )}
    </>
  );

  return (
    <div className="cleanup">
      <p className="subtitle cleanup-subtitle">{t('cleanup.subtitle')}</p>
      {failed && (
        <StateMessage
          kind="error"
          title={t('cleanup.error')}
          action={{
            label: t('state.retry'),
            onClick: () => {
              setFailed(false);
              setLoaded(null);
              setReloadKey((n) => n + 1);
            },
          }}
        />
      )}
      <MissingFolders api={api} disabled={disabled} />
      {items === null && !failed && <StateMessage kind="loading" title={t('cleanup.loading')} />}
      {items !== null && items.length === 0 && <StateMessage title={t('cleanup.empty')} />}
      {items !== null && tableItems.length > 0 && (
        <CandidateTable
          items={tableItems}
          renderSelect={renderSelect}
          renderDetail={renderDetail}
          zones={zones}
          initialOpen={focusId === null ? undefined : [focusId]}
        />
      )}
      {(elevatedItems.length > 0 || elevatedReport) && (
        <ElevatedGroup
          api={api}
          scanId={scanId}
          items={elevatedItems}
          onCleaned={(ids, freed) => onCleaned?.(ids, freed)}
          onReportChange={setElevatedReport}
        />
      )}
      <div className="cleanup-dock">
        <p className="cleanup-dock-sum">
          {chosen.length > 0 &&
            t('cleanup.selected', { count: chosen.length, size: bytes(chosenBytes) })}
        </p>
        {/* Junto al botón que la abre: al final de la lista no se veía y el botón parecía no hacer nada. */}
        {error !== null && (
          <p className="summary-strip cleanup-dock-error" data-tone="error" role="alert">
            {t('cleanup.previewFailed', { error: untrustedLabel(error) })}
          </p>
        )}
        <div className="cleanup-dock-actions">
          {items !== null && items.length > 0 && (
            <button
              type="button"
              className="btn-primary"
              ref={reviewButton}
              disabled={chosen.length === 0}
              onClick={() => void openPreview()}
            >
              {t('cleanup.previewButton')}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
