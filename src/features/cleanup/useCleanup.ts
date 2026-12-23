import { useCallback, useEffect, useMemo, useRef } from 'react';

import type { CleanupOutputEvent, IpcApi, RecycleBinDto } from '../../ipc/types';
import { cleanedCandidateIds } from './cleanup-model';
import {
  binProblem,
  buildPlan,
  noticeOf,
  runNoticeOf,
  type AdminRun,
  type BinOutcome,
  type CleanupNotice,
  type CleanupPlan,
  type CleanupRun,
  type PlanInput,
} from './session';

export type CleanupAction =
  | { type: 'plan-preparing' }
  | { type: 'plan-ready'; plan: CleanupPlan; revision: number; notice: CleanupNotice | null }
  | { type: 'plan-failed'; notice: CleanupNotice }
  | { type: 'plan-permanent'; ids: readonly number[]; on: boolean }
  | { type: 'plan-closed' }
  | { type: 'run-started'; run: CleanupRun }
  | { type: 'run-progress'; event: Parameters<Parameters<IpcApi['onCleanupProgress']>[0]>[0] }
  | { type: 'run-output'; event: CleanupOutputEvent }
  | { type: 'run-stopping' }
  | { type: 'run-finished'; run: CleanupRun }
  | { type: 'run-failed'; notice: CleanupNotice }
  | { type: 'run-dismissed' }
  | { type: 'bin-read'; letter: string; bin: RecycleBinDto | null }
  | { type: 'bin-emptying'; letter: string }
  | { type: 'bin-done'; outcome: BinOutcome };

export type AdminInput = Pick<AdminRun, 'drive' | 'scanId' | 'candidates' | 'revision'>;

export interface CleanupActions {
  /** Prepara el plan y abre la confirmación; `revision` es la de las recomendaciones elegidas. */
  prepare: (input: PlanInput, revision: number) => void;
  /** Vuelve a elegir: la selección no cambia. */
  close: () => void;
  setPermanent: (ids: readonly number[], on: boolean) => void;
  /** Pide el permiso de una herramienta y, con él, la mete en el plan. */
  approve: (plan: CleanupPlan, candidateId: number, revision: number) => void;
  start: (plan: CleanupPlan) => void;
  /** Corta la herramienta en marcha y no empieza lo demás. */
  stop: () => void;
  /** Repite solo esos candidatos con un plan nuevo; si hay algo que decidir, pasa por la confirmación. */
  retry: (input: PlanInput, revision: number) => void;
  startAdmin: (input: AdminInput) => void;
  /** Cierra el resultado. */
  dismiss: () => void;
  emptyBin: (letter: string) => void;
}

/** Las órdenes de limpieza viven aquí y no en la pantalla: terminan aunque se cambie de vista. */
export function useCleanup(
  api: IpcApi,
  dispatch: (action: CleanupAction) => void,
  markCleaned: (scanId: number, ids: readonly number[], bytes: number) => void,
  refreshDrives: () => void,
  /** Revisión de las recomendaciones en este momento. */
  currentRevision: () => number,
): CleanupActions {
  // Solo cuenta la última preparación pedida.
  const turn = useRef(0);

  useEffect(() => {
    let alive = true;
    const unlisten: (() => void)[] = [];
    const keep = (listening: Promise<() => void>) => {
      void listening.then(
        (fn) => {
          if (alive) unlisten.push(fn);
          else fn();
        },
        () => undefined,
      );
    };
    try {
      keep(
        api.onCleanupProgress((event) => {
          if (alive) dispatch({ type: 'run-progress', event });
        }),
      );
      keep(
        api.onCleanupOutput((event) => {
          if (alive) dispatch({ type: 'run-output', event });
        }),
      );
    } catch {
      // Sin los eventos se limpia igual; solo faltan la cuenta y la vista de terminal.
    }
    return () => {
      alive = false;
      for (const fn of unlisten) fn();
    };
  }, [api, dispatch]);

  const start = useCallback(
    (plan: CleanupPlan) => {
      const { preview } = plan;
      if (preview === null) return;
      // A preparation still pending must not replace the progress screen.
      turn.current += 1;
      const run = {
        kind: 'plan',
        plan,
        progress: null,
        started: [],
        finished: [],
        outputs: [],
        stepSince: null,
        since: null,
        took: null,
        stopping: false,
      } as const;
      dispatch({ type: 'run-started', run: { ...run, report: null } });
      const forever = new Set(plan.permanent);
      api
        .runCleanup(
          preview.plan_id,
          preview.items.map((i) => i.id),
          preview.items.filter((i) => forever.has(i.candidate_id)).map((i) => i.id),
        )
        .then(
          (report) => {
            dispatch({ type: 'run-finished', run: { ...run, report } });
            const ids = cleanedCandidateIds(plan.candidates, report);
            // Lo que iba dentro de otra limpieza se fue con ella.
            const inside = (preview.contained ?? [])
              .filter((c) => ids.includes(c.inside))
              .map((c) => c.candidate_id);
            // Con otra lista, esos ids ya son de otras carpetas.
            markCleaned(
              plan.scanId,
              plan.revision === currentRevision() ? [...ids, ...inside] : [],
              report.freed_bytes + report.moved_to_recycle_bin_bytes,
            );
          },
          (error: unknown) => dispatch({ type: 'run-failed', notice: runNoticeOf(error) }),
        );
    },
    [api, dispatch, markCleaned, currentRevision],
  );

  const prepare = useCallback(
    (input: PlanInput, revision: number, notice: CleanupNotice | null, then?: 'run') => {
      const mine = ++turn.current;
      dispatch({ type: 'plan-preparing' });
      buildPlan(api, input, revision).then(
        (plan) => {
          if (mine !== turn.current) return;
          const clear = plan.left.length + plan.skipped.length + plan.permanent.length === 0;
          // Con otra lista no se limpia ni se enseña: `plan-ready` también lo descarta.
          const same = revision === currentRevision();
          if (then === 'run' && clear && same && plan.preview !== null) start(plan);
          else dispatch({ type: 'plan-ready', plan, revision, notice });
        },
        (error: unknown) => {
          if (mine === turn.current) dispatch({ type: 'plan-failed', notice: noticeOf(error) });
        },
      );
    },
    [api, dispatch, start, currentRevision],
  );

  const approve = useCallback(
    (plan: CleanupPlan, candidateId: number, revision: number) => {
      const mine = ++turn.current;
      // Nothing else starts from the screen while the permission is being asked.
      dispatch({ type: 'plan-preparing' });
      const ask = async () => {
        // Un plan solo con ella: el de la pantalla no la lleva.
        const own = await api.buildPreview(plan.scanId, [candidateId]);
        const tool = own.items.find((i) => i.command?.verification === 'unknown');
        if (tool !== undefined) await api.confirmUnknownTool(own.plan_id, tool.id);
      };
      ask().then(
        () => {
          if (mine === turn.current) prepare(plan, revision, { kind: 'approved' });
        },
        (error: unknown) => {
          if (mine !== turn.current) return;
          const notice = noticeOf(error);
          dispatch({
            type: 'plan-ready',
            plan,
            revision,
            notice: notice.kind === 'cancelled' ? { kind: 'notApproved' } : notice,
          });
        },
      );
    },
    [api, dispatch, prepare],
  );

  const startAdmin = useCallback(
    (input: AdminInput) => {
      turn.current += 1;
      const run = {
        kind: 'admin',
        ...input,
        progress: null,
        started: [],
        finished: [],
        outputs: [],
        stepSince: null,
        since: null,
        took: null,
        stopping: false,
      } as const;
      dispatch({ type: 'run-started', run: { ...run, report: null } });
      const ids = input.candidates.map((c) => c.id);
      api.runElevatedRules(input.scanId, ids).then(
        (report) => {
          dispatch({ type: 'run-finished', run: { ...run, report } });
          const ended = new Set(
            report.items
              .filter((i) => ['done', 'partial', 'nothing'].includes(i.result))
              .map((i) => i.rule_id),
          );
          const cleaned = input.candidates.filter((c) => ended.has(c.rule_id)).map((c) => c.id);
          markCleaned(
            input.scanId,
            input.revision === currentRevision() ? cleaned : [],
            report.freed_bytes,
          );
        },
        (error: unknown) => dispatch({ type: 'run-failed', notice: runNoticeOf(error) }),
      );
    },
    [api, dispatch, markCleaned, currentRevision],
  );

  const stop = useCallback(() => {
    dispatch({ type: 'run-stopping' });
    // Si ya terminó no hay nada que parar: el resultado está al llegar.
    api.cancelCleanup().catch(() => undefined);
  }, [api, dispatch]);

  const emptyBin = useCallback(
    (letter: string) => {
      dispatch({ type: 'bin-emptying', letter });
      api.emptyRecycleBin(letter).then(
        (emptied) => {
          dispatch({ type: 'bin-done', outcome: { letter, emptied } });
          refreshDrives();
        },
        (error: unknown) => {
          dispatch({ type: 'bin-done', outcome: { letter, problem: binProblem(error) } });
          refreshDrives();
        },
      );
    },
    [api, dispatch, refreshDrives],
  );

  return useMemo<CleanupActions>(
    () => ({
      prepare: (input, revision) => prepare(input, revision, null),
      close: () => {
        turn.current += 1;
        dispatch({ type: 'plan-closed' });
      },
      setPermanent: (ids, on) => dispatch({ type: 'plan-permanent', ids, on }),
      approve,
      start,
      stop,
      retry: (input, revision) => prepare(input, revision, null, 'run'),
      startAdmin,
      dismiss: () => {
        // Nor may it start a cleanup after «Volver».
        turn.current += 1;
        dispatch({ type: 'run-dismissed' });
      },
      emptyBin,
    }),
    [approve, dispatch, emptyBin, prepare, start, startAdmin, stop],
  );
}
