import { useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { useApp } from '../../app/state';
import { StateMessage } from '../../components/StateMessage';
import { useI18n, type MessageKey } from '../../i18n';
import { zoneKey } from '../rule-texts';
import type { CandidateDto, DriveDto, ProtectedZoneDto } from '../../ipc/types';
import { driveDisplayName } from '../../lib/drive-label';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { ruleLoses, ruleName } from '../rule-name';
import { canScan } from '../summary/DriveList';
import { ScanProgress } from '../summary/ScanProgress';
import { isScanActive, scanStateFor } from '../summary/useScan';
import { isExecutable, reasonText } from './cleanup-model';
import { MissingFolders } from './MissingFolders';
import { ByHand, Icon, SettingsButton, useAmount, useWhen, Working } from './parts';
import { RecycleBinSection } from './RecycleBin';
import {
  isSelectable,
  offered,
  rowsOf,
  selectedIds,
  Sizes,
  type CleanupRow,
  type RowGroup,
} from './selection';
import type { CleanupNotice } from './session';
import { useRecommendations } from './useRecommendations';
import { heldBack, useToolCheck, type ToolCheck, type ToolChecks } from './useToolCheck';

const NO_IDS: readonly number[] = [];
/** Zonas protegidas que se nombran; el resto se cuenta. */
const ZONES_SHOWN = 20;

/** Casilla con estado intermedio: parte de lo que agrupa está marcado. */
function TriCheckbox({
  id,
  checked,
  mixed,
  label,
  disabled,
  onChange,
}: {
  id?: string;
  disabled?: boolean;
  checked: boolean;
  mixed: boolean;
  label?: string;
  onChange: (on: boolean) => void;
}) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ref.current !== null) ref.current.indeterminate = mixed;
  }, [mixed]);
  return (
    <input
      ref={ref}
      id={id}
      type="checkbox"
      data-tour="clean-check"
      aria-label={label}
      disabled={disabled}
      checked={checked}
      onChange={(event) => onChange(event.target.checked)}
    />
  );
}

interface RowProps {
  row: CleanupRow;
  sizes: Sizes;
  /** Sin esto la fila no lleva casilla. */
  selected?: ReadonlySet<number>;
  onSelect?: (items: readonly CandidateDto[], on: boolean) => void;
  initialOpen: boolean;
  /** Estado de la herramienta (solo limpiezas por comando): se ve sin desplegar la fila. */
  tools?: ToolChecks;
  children?: ReactNode;
}

const LEFT_OUT: Record<Extract<ToolCheck, { kind: 'left' }>['reason'], MessageKey> = {
  excluded_inside: 'cleanup.tool.excludedInside',
  protected_inside: 'cleanup.tool.protectedInside',
  missing: 'cleanup.tool.gone',
};

/** Lo que pasa con la herramienta de la fila, dicho antes de continuar (0.4.1). */
function ToolLine({ check, id, tools }: { check: ToolCheck; id: number; tools: ToolChecks }) {
  const { t } = useI18n();
  if (check.kind === 'unchecked') {
    return <p className="clean-tool">{t('cleanup.tool.unchecked')}</p>;
  }
  if (check.kind === 'checking') {
    return (
      <p className="clean-tool" aria-busy="true">
        {t('cleanup.tool.checking')}
      </p>
    );
  }
  if (check.kind === 'left') {
    return (
      <p className="clean-tool" data-tone="warn">
        {t(LEFT_OUT[check.reason])}
      </p>
    );
  }
  const tool = untrustedLabel(check.tool);
  if (check.kind === 'ready') {
    return (
      <p className="clean-tool" data-tone="ok">
        {t('cleanup.tool.ready', { tool })}
      </p>
    );
  }
  if (check.kind === 'missing') {
    return (
      <p className="clean-tool" data-tone="warn">
        {t('cleanup.tool.missing', { tool })}
      </p>
    );
  }
  const why =
    check.reasons.length > 0
      ? check.reasons.map((r) => reasonText(t, r)).join('; ')
      : (check.reason ?? '');
  if (check.kind === 'approval' && (tools.rechecking === id || tools.approving === id)) {
    return (
      <div className="clean-tool">
        <Working
          text={t(tools.rechecking === id ? 'cleanup.tool.rechecking' : 'cleanup.tool.asking', {
            tool,
          })}
        />
      </div>
    );
  }
  if (check.kind === 'approval') {
    return (
      <div className="clean-tool" data-tone="warn">
        <p>{t('cleanup.tool.approval', { tool })}</p>
        {why !== '' && (
          <p>
            <UntrustedText value={why} />
          </p>
        )}
        <button
          type="button"
          disabled={tools.approving !== null || tools.rechecking !== null}
          onClick={() => tools.approve(id)}
        >
          {t('cleanup.confirm.allow', { tool })}
        </button>
        {tools.refused === id && <p role="status">{t('cleanup.tool.refused')}</p>}
      </div>
    );
  }
  return (
    <div className="clean-tool" data-tone="warn">
      <p>{t(`cleanup.tool.${check.verification}`, { tool })}</p>
      {why !== '' && (
        <p>
          <UntrustedText value={why} />
        </p>
      )}
    </div>
  );
}

/** Una limpieza: nombre, qué se pierde y tamaño; sus carpetas salen al desplegarla (REQ-003). */
function Row({ row, sizes, selected, onSelect, initialOpen, tools, children }: RowProps) {
  const { t, lang } = useI18n();
  const amount = useAmount();
  const [open, setOpen] = useState(initialOpen);
  const name = ruleName(row.head, lang, t);
  const loses = ruleLoses(row.head, lang, t);
  const picked = row.items.filter((c) => selected?.has(c.id) === true);
  const check = tools?.checks.get(row.head.id);
  // Lo que no se puede ejecutar no se marca: así no entra en la cifra.
  const held = row.items.every((c) => heldBack(tools?.checks.get(c.id)));
  const id = `clean-${row.key}`;
  const many = row.items.length > 1;
  const title = (
    <>
      <span className="clean-name">
        <UntrustedText value={name} />
        {many && (
          <span className="clean-count">
            {' · '}
            {t('cleanup.folders', { count: row.items.length })}
          </span>
        )}
      </span>
      <span className="clean-phrase">
        {loses === null ? t('summary.losesUnknown') : <UntrustedText value={loses} />}
      </span>
    </>
  );
  return (
    <li className="clean-row" data-group={row.group} data-rule={row.head.rule_id}>
      {selected !== undefined && onSelect !== undefined ? (
        <>
          <TriCheckbox
            id={id}
            disabled={held}
            checked={!held && picked.length === row.items.length}
            mixed={picked.length > 0 && picked.length < row.items.length}
            onChange={(on) => onSelect(row.items, on)}
          />
          <label htmlFor={id}>{title}</label>
        </>
      ) : (
        <div className="clean-row-text">{title}</div>
      )}
      <span className="num clean-size" data-held={held || undefined}>
        {amount(row.bytes, row.upTo)}
      </span>
      {check !== undefined && tools !== undefined && (
        <div className="clean-tool-line">
          <ToolLine check={check} id={row.head.id} tools={tools} />
        </div>
      )}
      <button
        type="button"
        className="clean-open"
        data-tour="clean-open"
        aria-expanded={open}
        aria-controls={`${id}-paths`}
        aria-label={t('cleanup.foldersOf', { name: untrustedLabel(name) })}
        onClick={() => setOpen(!open)}
      >
        <Icon name="chevron" />
      </button>
      <div id={`${id}-paths`} className="clean-detail" hidden={!open}>
        <ul className="clean-paths">
          {row.items.map((c) => (
            <li key={c.id} data-cand-id={c.id}>
              {many && row.group !== 'admin' && selected !== undefined && onSelect !== undefined ? (
                <label>
                  <input
                    type="checkbox"
                    checked={selected.has(c.id)}
                    onChange={(event) => onSelect([c], event.target.checked)}
                  />
                  <UntrustedText value={c.path} />
                </label>
              ) : (
                <UntrustedText value={c.path} selectable />
              )}
              <span className="num">{amount(sizes.of(c), c.method === 'command')}</span>
            </li>
          ))}
        </ul>
        {many && row.group === 'admin' && <p className="clean-why">{t('cleanup.admin.whole')}</p>}
        {children}
      </div>
    </li>
  );
}

const HEADS: Record<'recreate' | 'look' | 'admin', { title: MessageKey; text: MessageKey }> = {
  recreate: { title: 'cleanup.group.recreate', text: 'cleanup.group.recreateText' },
  look: { title: 'cleanup.group.look', text: 'cleanup.group.lookText' },
  admin: { title: 'cleanup.group.admin', text: 'cleanup.group.adminText' },
};

function noticeText(
  notice: CleanupNotice | null,
  t: ReturnType<typeof useI18n>['t'],
): string | null {
  switch (notice?.kind) {
    case 'changed':
      return t('cleanup.notice.changed');
    case 'busy':
      return t('cleanup.notice.busy');
    case 'cancelled':
      return t('cleanup.notice.cancelled');
    case 'failed':
      return t('cleanup.notice.failed', { error: untrustedLabel(notice.message) });
    case 'runFailed':
      return t('cleanup.notice.runFailed', { error: untrustedLabel(notice.message) });
    default:
      return null;
  }
}

/** Paso «Elegir» (REQ-002 a REQ-004): la única lista de limpieza de la app. */
export function ChooseScreen({
  drive,
  onScanNow,
  onSchedule,
}: {
  drive: DriveDto;
  onScanNow: () => void;
  onSchedule: () => void;
}) {
  const { api, state, scan, scanLive, cleanup, setPicked, focusHandled } = useApp();
  const { t, bytes, number } = useI18n();
  const amount = useAmount();
  const when = useWhen();
  const listRef = useRef<HTMLDivElement>(null);
  const [elevationOn, setElevationOn] = useState(false);
  const [elevationBlocked, setElevationBlocked] = useState(false);
  const readOnly = state.readOnly !== null && state.readOnly.scanId === state.scanId;
  // Solo se limpia sobre el análisis vivo (REQ-084).
  const scanId = readOnly ? null : state.scanId;
  const revision = state.recommendationsRevision;
  const { data, retry } = useRecommendations(api, scanId, revision);
  const cleaned = state.cleaned?.scanId === scanId ? state.cleaned.ids : NO_IDS;

  useEffect(() => {
    let alive = true;
    api.elevationAvailable().then(
      (ok) => alive && setElevationOn(ok),
      () => undefined,
    );
    // The folder of the app is open to other accounts: say why the cleanups that need
    // administrator rights are not offered, instead of the generic "do it by hand".
    api.elevationStatus().then(
      (status) => alive && setElevationBlocked(status === 'open_folder'),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api]);

  const all = data === null || data === 'error' ? null : data.items;
  const sizes = useMemo(() => new Sizes(all ?? [], cleaned), [all, cleaned]);
  const items = useMemo(() => offered(all ?? [], cleaned, sizes), [all, cleaned, sizes]);
  const rows = useMemo(() => rowsOf(items, elevationOn, sizes), [items, elevationOn, sizes]);
  const tools = useToolCheck(api, scanId, items);
  const selected = useMemo(() => {
    const all = selectedIds(state.picked, state.queued, items, elevationOn);
    for (const [id, check] of tools.checks) if (heldBack(check)) all.delete(id);
    return all;
  }, [state.picked, state.queued, items, elevationOn, tools.checks]);
  const heldRows = rows.filter(
    (row) =>
      (row.group === 'recreate' || row.group === 'look') &&
      row.items.every((c) => heldBack(tools.checks.get(c.id))),
  );
  const of = (group: RowGroup) => rows.filter((row) => row.group === group);

  // Al llegar desde Explorar, la carpeta pedida queda desplegada y a la vista.
  const focus = state.focusCandidate;
  useEffect(() => {
    if (all === null || focus === null) return;
    listRef.current
      ?.querySelector(`[data-cand-id="${focus}"]`)
      ?.scrollIntoView?.({ block: 'center' });
    focusHandled();
  }, [all, focus, focusHandled]);

  const select = (list: readonly CandidateDto[], on: boolean) => {
    if (state.preparing) return;
    const next = new Set(selected);
    for (const c of list) {
      if (!isSelectable(c, elevationOn) || heldBack(tools.checks.get(c.id))) continue;
      if (on) next.add(c.id);
      else next.delete(c.id);
    }
    setPicked([...next]);
  };

  const chosen = items.filter((c) => selected.has(c.id) && isExecutable(c));
  const chosenRows = rowsOf(chosen, elevationOn, sizes);
  const adminChosen = items.filter((c) => selected.has(c.id) && !isExecutable(c));
  const manual = of('manual');
  const info = of('info');
  const zones: readonly ProtectedZoneDto[] = data === null || data === 'error' ? [] : data.zones;
  const protectedCount = zones.length + info.reduce((sum, row) => sum + row.items.length, 0);
  const total = (list: readonly CleanupRow[]) => sizes.total(list.flatMap((row) => row.items));
  // Lo que una herramienta no va a limpiar no cuenta en la cifra del grupo (0.4.1).
  const runnable = (list: readonly CleanupRow[]) =>
    list
      .map((row) => ({ ...row, items: row.items.filter((c) => !heldBack(tools.checks.get(c.id))) }))
      .filter((row) => row.items.length > 0);
  const upTo = (list: readonly CleanupRow[]) => list.some((row) => row.upTo);
  const scanning = isScanActive(scan.state);
  const scanHere = scanStateFor(scan, drive.letter);
  const scanningHere = isScanActive(scanHere);
  const notice = noticeText(state.notice, t);
  const name = driveDisplayName(drive);

  const rowOf = (row: CleanupRow, children?: ReactNode) => {
    const box = row.group === 'recreate' || row.group === 'look' || row.group === 'admin';
    return (
      <Row
        key={row.key}
        row={row}
        sizes={sizes}
        selected={box ? selected : undefined}
        onSelect={box ? select : undefined}
        initialOpen={focus !== null && row.items.some((c) => c.id === focus)}
        tools={row.head.method === 'command' && isExecutable(row.head) ? tools : undefined}
      >
        {children ??
          (row.head.has_settings_action && <SettingsButton api={api} id={row.head.id} />)}
      </Row>
    );
  };

  const group = (key: 'recreate' | 'look' | 'admin', footer?: ReactNode) => {
    const list = of(key);
    if (list.length === 0) return null;
    // Lo que no se puede ejecutar no entra en «elegir todo».
    const own = list.flatMap((row) => row.items).filter((c) => !heldBack(tools.checks.get(c.id)));
    const marked = own.filter((c) => selected.has(c.id)).length;
    const titleId = `clean-group-${key}`;
    // Solo lo que se vuelve a crear se marca de golpe: lo demás se mira uno a uno.
    const whole = key === 'recreate';
    return (
      <section className="clean-group" aria-labelledby={titleId}>
        <div className="clean-group-head" data-plain={whole ? undefined : 'true'}>
          {whole && (
            <TriCheckbox
              checked={marked === own.length}
              mixed={marked > 0 && marked < own.length}
              label={t('cleanup.chooseAll', { name: t(HEADS[key].title) })}
              onChange={(on) => select(own, on)}
            />
          )}
          <h2 id={titleId}>{t(HEADS[key].title)}</h2>
          <span className="num">{amount(total(runnable(list)), upTo(runnable(list)))}</span>
          <p>{t(HEADS[key].text)}</p>
        </div>
        <ul className="clean-rows">{list.map((row) => rowOf(row))}</ul>
        {footer}
      </section>
    );
  };

  const zoneName = (zone: ProtectedZoneDto) => {
    const known = zoneKey(zone.name);
    return known === undefined ? zone.name : t(known);
  };
  const scanButton = canScan(drive) && (
    <button
      type="button"
      className={scanId === null ? 'btn-primary' : undefined}
      aria-busy={scanning || undefined}
      onClick={() => {
        if (scanning) return;
        // El botón desaparece mientras se analiza: el foco no se queda en el aire.
        listRef.current?.querySelector('h1')?.focus();
        onScanNow();
      }}
    >
      {t(scanning ? 'cleanup.scanning' : 'cleanup.scanNow')}
    </button>
  );
  const finishedAt = readOnly
    ? state.readOnly?.finishedAtMs
    : scanId !== null
      ? state.scanStats?.finishedAtMs
      : state.saved[drive.letter]?.finished_at_ms;
  const hasRows = chosen.length + of('recreate').length + of('look').length > 0;

  return (
    <div className="clean" ref={listRef}>
      <header className="clean-head" inert={state.preparing}>
        <div>
          <h1 tabIndex={-1}>
            {t('cleanup.title')} <UntrustedText value={name} />
          </h1>
          {finishedAt !== undefined && finishedAt > 0 && (
            <p className="clean-meta">{t('cleanup.analyzed', { when: when(finishedAt) })}</p>
          )}
        </div>
        <div className="clean-head-actions">
          <button type="button" data-tour="schedule" onClick={onSchedule}>
            {t('cleanup.schedule')}
          </button>
          {scanningHere ? (
            <button type="button" onClick={scan.cancel}>
              {t(
                scanHere.status === 'scanning' && scanHere.cancelling
                  ? 'summary.cancelling'
                  : 'summary.cancel',
              )}
            </button>
          ) : (
            scanId !== null && scanButton
          )}
        </div>
      </header>
      {/* Lo elegido ya se está preparando: hasta que acabe no se puede cambiar (0.4.2). */}
      <div className="clean-body" inert={state.preparing}>
        {scanningHere && (
          <ScanProgress
            drive={drive}
            progress={scanHere.status === 'scanning' ? scanHere.progress : null}
            elapsedMs={scanLive?.elapsedMs ?? 0}
          />
        )}
        {scanId === null && !scanningHere && (
          <section className="clean-start">
            <p>{finishedAt === undefined ? t('cleanup.needsScan') : t('cleanup.needsFreshScan')}</p>
            {scanButton}
          </section>
        )}
        {scanId !== null && data === null && (
          <StateMessage kind="loading" title={t('cleanup.loading')} />
        )}
        {data === 'error' && (
          <StateMessage
            kind="error"
            title={t('cleanup.error')}
            action={{ label: t('state.retry'), onClick: retry }}
          />
        )}
        {all !== null && rows.length === 0 && <StateMessage title={t('cleanup.empty')} />}
        {/* Columnas fijas (0.4.2): al desplegar una fila crece la suya y nada salta a otra. */}
        <div className="clean-cols">
          <div className="clean-col">{group('recreate')}</div>
          <div className="clean-cols-rest">
            <div className="clean-col">
              {group('look')}
              <RecycleBinSection drive={drive} />
            </div>
            <div className="clean-col">
              {group(
                'admin',
                <div className="clean-action-row">
                  <p role="status">
                    {adminChosen.length === 0
                      ? t('cleanup.admin.none')
                      : t('cleanup.admin.chosen', { size: bytes(sizes.total(adminChosen)) })}
                  </p>
                  <button
                    type="button"
                    onClick={() => {
                      if (scanId === null) return;
                      if (adminChosen.length === 0) {
                        listRef.current
                          ?.querySelector<HTMLElement>(
                            '[data-group="admin"] input[type="checkbox"]',
                          )
                          ?.focus();
                        return;
                      }
                      const rules = new Set(adminChosen.map((c) => c.rule_id));
                      // Van todas las carpetas de la regla, también las que ya están vacías.
                      const candidates = (all ?? []).filter(
                        (c) => c.actionability.kind === 'elevated' && rules.has(c.rule_id),
                      );
                      cleanup.startAdmin({ scanId, drive, candidates, revision });
                    }}
                  >
                    {t(adminChosen.length === 0 ? 'cleanup.pick' : 'cleanup.admin.run')}
                  </button>
                </div>,
              )}
              {data !== null && data !== 'error' && (
                <MissingFolders api={api} disabled={data.disabled} />
              )}
              {manual.length > 0 && (
                <details className="clean-more">
                  <summary>{t('cleanup.group.manual', { count: number(manual.length) })}</summary>
                  <p>{t('cleanup.group.manualText')}</p>
                  {elevationBlocked &&
                    manual.some((row) => row.head.actionability.kind === 'elevated') && (
                      <p className="clean-note">{t('cleanup.group.adminBlocked')}</p>
                    )}
                  <ul className="clean-rows">
                    {manual.map((row) =>
                      rowOf(
                        row,
                        <>
                          <ByHand
                            candidate={row.head}
                            command={row.head.guide_text ?? row.head.official_action}
                          />
                          {row.head.has_settings_action && (
                            <SettingsButton api={api} id={row.head.id} />
                          )}
                        </>,
                      ),
                    )}
                  </ul>
                </details>
              )}
              {zones.length + info.length > 0 && (
                <details className="clean-more">
                  <summary>{t('cleanup.group.protected', { count: protectedCount })}</summary>
                  {info.length > 0 && (
                    <ul className="clean-rows">
                      {info.map((row) =>
                        rowOf(
                          row,
                          <>
                            <p className="clean-why">
                              {t(
                                row.head.protected
                                  ? 'cleanup.informative.protected'
                                  : `cleanup.informative.${row.head.actionability.reason ?? 'dangerous'}`,
                              )}
                            </p>
                            <ByHand candidate={row.head} command={row.head.official_action} />
                            {row.head.has_settings_action && (
                              <SettingsButton api={api} id={row.head.id} />
                            )}
                          </>,
                        ),
                      )}
                    </ul>
                  )}
                  <ul className="clean-zones">
                    {zones.slice(0, ZONES_SHOWN).map((zone) => (
                      <li key={zone.node_id}>
                        <UntrustedText value={zoneName(zone)} />
                        <span className="num">{bytes(zone.on_disk)}</span>
                      </li>
                    ))}
                  </ul>
                  {zones.length > ZONES_SHOWN && (
                    <p>
                      {t('cleanup.group.moreZones', { count: number(zones.length - ZONES_SHOWN) })}
                    </p>
                  )}
                </details>
              )}
            </div>
          </div>
        </div>
      </div>
      {(hasRows || notice !== null) && (
        <footer className="clean-foot">
          <div className="clean-foot-text">
            {notice !== null && (
              <p role="alert" className="clean-note" data-tone="warn">
                {notice}
              </p>
            )}
            {state.preparing && <Working text={t('cleanup.preparing')} />}
            {!state.preparing && tools.checking && <Working text={t('cleanup.tool.checkingAll')} />}
            {hasRows && !state.preparing && !tools.checking && (
              // Solo se anuncia la cifra, no la lista.
              <p role="status" aria-atomic="true">
                {chosenRows.length === 0 ? (
                  t('cleanup.pickHint')
                ) : (
                  <>
                    <b>{t('cleanup.chosen', { count: chosenRows.length })}</b>
                    {' · '}
                    <span className="num">{amount(sizes.total(chosen), upTo(chosenRows))}</span>
                  </>
                )}
              </p>
            )}
            {heldRows.length > 0 && !tools.checking && (
              // Information, not a risk: the rows say why each one is left out.
              <p className="clean-note">
                {t('cleanup.tool.held', {
                  count: heldRows.length,
                  size: bytes(total(heldRows)),
                })}
              </p>
            )}
          </div>
          {hasRows &&
            (chosenRows.length === 0 ? (
              <button
                type="button"
                className="clean-go"
                onClick={() =>
                  listRef.current
                    ?.querySelector<HTMLElement>('.clean-row > input[type="checkbox"]')
                    ?.focus()
                }
              >
                {t('cleanup.pick')}
              </button>
            ) : (
              <button
                type="button"
                className="btn-primary"
                data-tour="clean-next"
                aria-busy={state.preparing || tools.checking || undefined}
                onClick={() => {
                  if (scanId === null || all === null || state.preparing || tools.checking) return;
                  cleanup.prepare(
                    { scanId, drive, candidates: all, ids: chosen.map((c) => c.id) },
                    revision,
                  );
                }}
              >
                {t(state.notice?.kind === 'failed' ? 'state.retry' : 'cleanup.continue')}
              </button>
            ))}
        </footer>
      )}
    </div>
  );
}
