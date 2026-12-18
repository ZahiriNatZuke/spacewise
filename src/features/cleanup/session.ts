// Plan, progreso y resultado de una limpieza, en el estado global (REQ-001): el plan vale para un
// análisis y una lista de recomendaciones; la limpieza en marcha y su resultado siguen a la vista
// aunque se cambie de disco o de pantalla.
import { IpcError } from '../../ipc/types';
import type {
  CandidateDto,
  CleanItemDto,
  CleanReportDto,
  CleanupOutputEvent,
  CleanupProgressEvent,
  DriveDto,
  ElevatedReportDto,
  EmptiedBinDto,
  IpcApi,
  PreviewDto,
  PreviewItemDto,
  PreviewSkippedDto,
} from '../../ipc/types';
import { isBlocked, needsApproval } from './cleanup-model';

export interface PlanInput {
  scanId: number;
  drive: DriveDto;
  candidates: readonly CandidateDto[];
  /** Candidatos elegidos. */
  ids: readonly number[];
  /** Candidatos que se borrarán para siempre, si el plan lo permite. */
  permanent?: readonly number[];
}

export interface CleanupPlan extends PlanInput {
  permanent: readonly number[];
  /** Lista de recomendaciones con la que se hizo: con otra, estos ids ya son de otras carpetas. */
  revision: number;
  /** Lo que se va a limpiar; `null` si nada de lo elegido se puede limpiar ahora. */
  preview: PreviewDto | null;
  /** Herramientas sin permiso, no fiables o bloqueadas: fuera del plan y de sus cifras (REQ-006). */
  left: readonly PreviewItemDto[];
  /** Herramientas que no están en este equipo. */
  skipped: readonly PreviewSkippedDto[];
}

export interface PlanRun {
  kind: 'plan';
  plan: CleanupPlan;
  /** Último elemento que empezó; `null` hasta el primero (p. ej. con un diálogo de Windows abierto). */
  progress: CleanupProgressEvent | null;
  /** Reglas que ya empezaron, en orden: la cuenta va por filas y no por carpetas. */
  started: readonly string[];
  /** Lo que ya terminó, con su resultado y su cifra exacta, en orden (0.4.1): la lista en vivo. */
  finished: readonly CleanItemDto[];
  /** Lo que han escrito las herramientas de esta limpieza, en orden (0.4.2): la vista de terminal. */
  outputs: readonly CleanupOutputEvent[];
  /** Cuándo empezó el paso en curso (ms), para decir cuánto lleva. */
  stepSince: number | null;
  /** Cuándo empezó el primer paso: lo que tarde la persona en responder a Windows no cuenta. */
  since: number | null;
  /** Cuánto tardó en total, al terminar (ms). */
  took: number | null;
  stopping: boolean;
  report: CleanReportDto | null;
}

export interface AdminRun {
  kind: 'admin';
  drive: DriveDto;
  scanId: number;
  /** Todas las carpetas de cada regla elegida: el ayudante limpia la regla entera. */
  candidates: readonly CandidateDto[];
  revision: number;
  progress: CleanupProgressEvent | null;
  started: readonly string[];
  finished: readonly CleanItemDto[];
  outputs: readonly CleanupOutputEvent[];
  stepSince: number | null;
  since: number | null;
  took: number | null;
  stopping: boolean;
  report: ElevatedReportDto | null;
}

export type CleanupRun = PlanRun | AdminRun;

/** `plan_id` del progreso de una limpieza de administrador, que no tiene plan. */
export const ADMIN_PLAN_ID = 'admin';

/** El `plan_id` que lleva el progreso de esta limpieza. */
export function progressId(run: CleanupRun): string | undefined {
  return run.kind === 'admin' ? ADMIN_PLAN_ID : run.plan.preview?.plan_id;
}

/** Lo nuevo de una herramienta reemplaza lo suyo: el evento trae siempre sus últimas líneas enteras. */
export function withOutput(
  outputs: readonly CleanupOutputEvent[],
  event: CleanupOutputEvent,
): readonly CleanupOutputEvent[] {
  return outputs.some((o) => o.id === event.id)
    ? outputs.map((o) => (o.id === event.id ? event : o))
    : [...outputs, event];
}

export function driveOfRun(run: CleanupRun): DriveDto {
  return run.kind === 'plan' ? run.plan.drive : run.drive;
}

/** Por qué se quedó como estaba la pantalla: se dice junto al botón. */
export type CleanupNotice =
  | { kind: 'changed' }
  | { kind: 'approved' }
  | { kind: 'notApproved' }
  | { kind: 'cancelled' }
  | { kind: 'busy' }
  | { kind: 'failed'; message: string }
  /** Falló a media limpieza: puede que algo sí se limpiara. */
  | { kind: 'runFailed'; message: string };

export function noticeOf(error: unknown): CleanupNotice {
  if (error instanceof IpcError && error.code === 'Cancelled') return { kind: 'cancelled' };
  if (error instanceof IpcError && error.code === 'Busy') return { kind: 'busy' };
  return { kind: 'failed', message: error instanceof Error ? error.message : String(error) };
}

/** Rechazada no llegó a empezar; con cualquier otro fallo pudo limpiarse algo. */
export function runNoticeOf(error: unknown): CleanupNotice {
  const notice = noticeOf(error);
  const refused = error instanceof IpcError && error.code === 'Rejected';
  return notice.kind === 'failed' && !refused ? { ...notice, kind: 'runFailed' } : notice;
}

/** Cómo acabó el último vaciado de la Papelera. */
export interface BinOutcome {
  letter: string;
  emptied?: EmptiedBinDto;
  /** `changed`: el disco o su Papelera ya no eran los de la pregunta; no se borró nada. */
  problem?: 'cancelled' | 'busy' | 'changed' | 'failed';
}

export function binProblem(error: unknown): BinOutcome['problem'] {
  if (!(error instanceof IpcError)) return 'failed';
  if (error.code === 'Cancelled') return 'cancelled';
  if (error.code === 'Busy') return 'busy';
  return error.code === 'Rejected' ? 'changed' : 'failed';
}

function stays(item: PreviewItemDto): boolean {
  return isBlocked(item.command) || needsApproval(item.command);
}

/**
 * Prepara el plan con lo elegido. El motor exige que la orden coincida con el plan, así que lo que
 * no puede correr se aparta rehaciéndolo sin ello.
 */
export async function buildPlan(
  api: IpcApi,
  input: PlanInput,
  revision: number,
): Promise<CleanupPlan> {
  const left: PreviewItemDto[] = [];
  let ids = [...input.ids];
  let preview = await api.buildPreview(input.scanId, ids);
  const skipped = preview.skipped ?? [];
  // Cada vuelta aparta al menos una: termina siempre.
  for (;;) {
    const out = preview.items.filter(stays);
    if (out.length === 0) break;
    left.push(...out);
    const gone = new Set([...out, ...skipped].map((item) => item.candidate_id));
    ids = ids.filter((id) => !gone.has(id));
    if (ids.length === 0) break;
    preview = await api.buildPreview(input.scanId, ids);
  }
  const runs = ids.length > 0 && preview.items.length > 0;
  const allowed = new Set(
    runs ? preview.items.filter((i) => i.permanent_allowed).map((i) => i.candidate_id) : [],
  );
  return {
    ...input,
    revision,
    permanent: (input.permanent ?? []).filter((id) => allowed.has(id)),
    preview: runs ? preview : null,
    left,
    skipped,
  };
}

/** Reglas distintas de un plan: «2 de 4» cuenta filas. */
export function planRows(preview: PreviewDto | null): number {
  return new Set((preview?.items ?? []).map((i) => i.rule_id)).size;
}
