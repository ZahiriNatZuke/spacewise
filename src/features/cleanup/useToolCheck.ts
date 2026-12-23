import { useCallback, useEffect, useMemo, useState } from 'react';

import type {
  CandidateDto,
  IpcApi,
  PreviewDto,
  PreviewSkippedDto,
  ReasonDto,
} from '../../ipc/types';
import { isExecutable } from './cleanup-model';

/**
 * Cómo está la herramienta de una limpieza por comando antes de continuar (0.4.1): la pantalla de
 * elegir lo dice ya, y lo que no se puede ejecutar no cuenta en la cifra ni se puede marcar.
 */
export type ToolCheck =
  | { kind: 'checking' }
  /** Verificada: Spacewise la ejecuta sola. */
  | { kind: 'ready'; tool: string }
  /** Versión que Spacewise no conoce: hace falta el permiso de la persona. */
  | { kind: 'approval'; tool: string; reasons: readonly ReasonDto[]; reason?: string }
  /** No confiable, sin verificar o parada por un archivo de configuración. */
  | {
      kind: 'stopped';
      tool: string;
      verification: 'untrusted' | 'not_verified' | 'blocked';
      reasons: readonly ReasonDto[];
      reason?: string;
    }
  /** La herramienta no está en este equipo. */
  | { kind: 'missing'; tool: string }
  /** Left out of the plan for what it holds, or because it is gone. */
  | { kind: 'left'; reason: Exclude<PreviewSkippedDto['reason'], 'tool_not_found'> }
  /** No se pudo comprobar ahora: se comprueba otra vez al continuar. */
  | { kind: 'unchecked' };

/** Solo lo que está verificado (o no se pudo comprobar y se vuelve a mirar) se puede marcar. */
export function heldBack(check: ToolCheck | undefined): boolean {
  return (
    check?.kind === 'approval' ||
    check?.kind === 'stopped' ||
    check?.kind === 'missing' ||
    check?.kind === 'left'
  );
}

/** Las limpiezas que ejecuta una herramienta: las únicas que hay que comprobar. */
export function commandIds(items: readonly CandidateDto[]): number[] {
  return items
    .filter((c) => c.method === 'command' && isExecutable(c) && !c.protected)
    .map((c) => c.id);
}

/** Lo que dice la vista previa de cada candidato de comando. */
export function checksOf(ids: readonly number[], preview: PreviewDto): Map<number, ToolCheck> {
  const out = new Map<number, ToolCheck>();
  for (const skip of preview.skipped ?? []) {
    out.set(
      skip.candidate_id,
      skip.reason === 'tool_not_found'
        ? { kind: 'missing', tool: skip.tool }
        : { kind: 'left', reason: skip.reason },
    );
  }
  for (const item of preview.items) {
    const command = item.command;
    if (command === undefined) continue;
    const reasons = command.reasons ?? [];
    const why = command.reason === undefined ? {} : { reason: command.reason };
    switch (command.verification) {
      case 'verified':
        out.set(item.candidate_id, { kind: 'ready', tool: command.tool });
        break;
      case 'unknown':
        out.set(item.candidate_id, { kind: 'approval', tool: command.tool, reasons, ...why });
        break;
      default:
        out.set(item.candidate_id, {
          kind: 'stopped',
          tool: command.tool,
          verification: command.verification,
          reasons,
          ...why,
        });
    }
  }
  for (const id of ids) if (!out.has(id)) out.set(id, { kind: 'unchecked' });
  return out;
}

export interface ToolChecks {
  checks: ReadonlyMap<number, ToolCheck>;
  checking: boolean;
  /** Candidato cuyo permiso se está pidiendo ahora. */
  approving: number | null;
  /** Candidato con el permiso recién dado: su herramienta se está comprobando otra vez (0.4.2). */
  rechecking: number | null;
  /** El último permiso pedido no se dio (el diálogo se canceló o falló). */
  refused: number | null;
  approve: (candidateId: number) => void;
}

/**
 * Comprueba las herramientas de las limpiezas por comando en cuanto hay recomendaciones: arma una
 * vista previa solo con ellas (no cambia nada en el disco). Ese plan no se confirma nunca: queda en
 * el almacén de planes del motor, que guarda los últimos ocho, y la pantalla de revisar arma el
 * suyo al continuar.
 */
export function useToolCheck(
  api: IpcApi,
  scanId: number | null,
  items: readonly CandidateDto[],
): ToolChecks {
  const ids = useMemo(() => commandIds(items), [items]);
  const key = `${scanId ?? ''}:${ids.join(',')}`;
  const [round, setRound] = useState(0);
  const [result, setResult] = useState<{ key: string; checks: Map<number, ToolCheck> } | null>(
    null,
  );
  const [approving, setApproving] = useState<number | null>(null);
  const [rechecking, setRechecking] = useState<number | null>(null);
  const [refused, setRefused] = useState<number | null>(null);

  useEffect(() => {
    if (scanId === null || ids.length === 0) return;
    let alive = true;
    api.buildPreview(scanId, ids).then(
      (preview) => {
        if (!alive) return;
        setResult({ key, checks: checksOf(ids, preview) });
        setRechecking(null);
      },
      () => {
        if (!alive) return;
        setResult({ key, checks: new Map(ids.map((id) => [id, { kind: 'unchecked' }])) });
        setRechecking(null);
      },
    );
    return () => {
      alive = false;
    };
    // `key` resume `scanId` e `ids`; `round` vuelve a comprobar tras dar un permiso.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, key, round]);

  const approve = useCallback(
    (candidateId: number) => {
      if (scanId === null) return;
      setApproving(candidateId);
      setRefused(null);
      const ask = async () => {
        // Un plan solo con ella, como en la revisión.
        const own = await api.buildPreview(scanId, [candidateId]);
        const tool = own.items.find((i) => i.command?.verification === 'unknown');
        if (tool !== undefined) await api.confirmUnknownTool(own.plan_id, tool.id);
      };
      ask().then(
        () => {
          setApproving(null);
          setRechecking(candidateId);
          setRound((n) => n + 1);
        },
        () => {
          setApproving(null);
          setRefused(candidateId);
        },
      );
    },
    [api, scanId],
  );

  const current = result !== null && result.key === key ? result.checks : null;
  const checks = useMemo(
    () => current ?? new Map<number, ToolCheck>(ids.map((id) => [id, { kind: 'checking' }])),
    [current, ids],
  );
  return {
    checks,
    checking: scanId !== null && ids.length > 0 && (current === null || rechecking !== null),
    approving,
    rechecking,
    refused,
    approve,
  };
}
