// Contract of the Rust IPC layer (src-tauri/src/ipc). Field names are the ones serde writes
// (snake_case); command arguments are camelCase because Tauri converts them. No cleanup command
// takes a path, a pattern, a hash or a rule flag: they take ids only (REQ-057).

/** Closed list of error codes the backend returns (`ErrorCode` in error.rs). */
export type ErrorCode =
  | 'InvalidArgument'
  | 'NotFound'
  | 'NoScan'
  | 'Busy'
  | 'Rejected'
  | 'Cancelled'
  | 'ReadOnly'
  | 'Failed'
  | 'Internal';

export const ERROR_CODES: readonly ErrorCode[] = [
  'InvalidArgument',
  'NotFound',
  'NoScan',
  'Busy',
  'Rejected',
  'Cancelled',
  'ReadOnly',
  'Failed',
  'Internal',
];

/** Wire shape of a rejected command. */
export interface IpcErrorPayload {
  code: ErrorCode;
  message: string;
}

/** Typed error thrown by every client function. */
export class IpcError extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode, message: string) {
    super(message);
    this.name = 'IpcError';
    this.code = code;
  }
}

export type NodeId = number;

export interface DriveDto {
  letter: string;
  root: string;
  class: 'fixed' | 'removable';
  total_bytes: number;
  free_bytes: number;
}

export interface ScanStarted {
  scan_id: number;
}

export type Category =
  | 'games'
  | 'apps'
  | 'system'
  | 'dev'
  | 'other'
  | 'cache'
  | 'personal'
  | 'cloud'
  | 'unaccounted'
  | 'free';

export type NodeFlag =
  'hardlink' | 'cloud_only' | 'unreadable' | 'not_entered' | 'truncated' | 'compressed' | 'sparse';

export interface OthersView {
  count: number;
  logical: number;
  on_disk: number;
}

export interface NodeView {
  id: NodeId;
  name: string;
  kind: 'dir' | 'file';
  category: Category;
  logical: number;
  on_disk: number;
  /** Omitted by the backend when empty. */
  flags?: NodeFlag[];
  /** Omitted by the backend when empty. */
  children?: NodeView[];
  others?: OthersView;
  /** Omitted by the backend when false. */
  more?: boolean;
}

export interface ExplorerView {
  version: number;
  root: NodeView;
}

export type Risk = 'seguro' | 'revisar' | 'peligroso';
export type Method = 'command' | 'delete' | 'recycle';
export type InformativeReason = 'removable_volume' | 'requires_admin' | 'dangerous';

export interface ActionabilityDto {
  kind: 'executable' | 'guide' | 'informative';
  /** Only for `informative`. */
  reason?: InformativeReason;
}

export interface CandidateDto {
  id: number;
  rule_id: string;
  node_id: NodeId;
  path: string;
  risk: Risk;
  method: Method;
  regenerates: boolean;
  actionability: ActionabilityDto;
  preselected: boolean;
  permanent_delete_allowed: boolean;
  freeable_bytes: number;
  logical_bytes: number;
  files: number;
  shared_files: number;
  cloud_files: number;
  unreadable_files: number;
  from_tree_only: boolean;
  nested_in?: number;
}

export interface DisabledRuleDto {
  id: string;
  reason: string;
}

export interface RecommendationsPage {
  scan_id: number;
  total: number;
  offset: number;
  total_freeable_bytes: number;
  items: CandidateDto[];
  disabled: DisabledRuleDto[];
  rules_note?: string;
}

/** Settings file contents: marker name to the path the user configured. */
export interface Settings {
  version: number;
  markers: Record<string, string>;
}

export interface SettingsDto {
  settings: Settings;
  read_only: boolean;
  rejected: string | null;
}

export interface DeleteLocalDataDto {
  removed_files: number;
  removed_dirs: number;
  failed_count: number;
  failed: string[];
}

export type Verification = 'verified' | 'unknown' | 'untrusted' | 'not_verified';

export interface PreviewCommandDto {
  command_line: string;
  verification: Verification;
  reason?: string;
  sha256?: string;
}

export interface PreviewItemDto {
  id: number;
  candidate_id: number;
  rule_id: string;
  path: string;
  size_on_disk: number;
  action: 'recycle' | 'command';
  permanent_allowed: boolean;
  command?: PreviewCommandDto;
}

export interface PreviewDto {
  plan_id: string;
  items: PreviewItemDto[];
  total_bytes: number;
}

export interface CleanItemDto {
  id: number;
  rule_id: string;
  path: string;
  size_on_disk: number;
  action: 'recycle' | 'permanent_delete' | 'command';
  command_line?: string;
  /** Stable token: `recycled`, `freed`, `dry_run`, `skipped:...`, ... */
  result: string;
}

export interface CleanReportDto {
  plan_id: string;
  dry_run: boolean;
  items: CleanItemDto[];
  cancelled: boolean;
  lock_was_abandoned: boolean;
  log_errors: number;
  freed_bytes: number;
  moved_to_recycle_bin_bytes: number;
}

export interface EmptiedBinDto {
  bytes: number;
  items: number;
}

/** One JSON Lines record of the operations log, as written. */
export type OplogRecord = Record<string, unknown>;

export interface OplogPage {
  total: number;
  offset: number;
  items: OplogRecord[];
}

export interface ExportDto {
  exported: boolean;
  lines: number;
}

export interface TopDto {
  name: string;
  allocated_bytes: number;
}

/** Payload of `scan://progress`. */
export interface ProgressEvent {
  scan_id: number;
  entries: number;
  directories: number;
  logical_bytes: number;
  allocated_bytes: number;
  access_denied: number;
  elapsed_ms: number;
  top: TopDto[];
  done: boolean;
  cancelled: boolean;
}

export type ScanOutcome = 'completed' | 'cancelled' | 'failed';

/** Payload of `scan://finished`. */
export interface FinishedEvent {
  scan_id: number;
  outcome: ScanOutcome;
  message?: string;
  entries: number;
}

export const PROGRESS_EVENT = 'scan://progress';
export const FINISHED_EVENT = 'scan://finished';

export type Unlisten = () => void;

/** The whole surface the UI uses. The real client and the mock both implement it. */
export interface IpcApi {
  listDrives(): Promise<DriveDto[]>;
  startScan(letter: string): Promise<ScanStarted>;
  cancelScan(scanId: number): Promise<void>;
  getNode(scanId: number, nodeId: NodeId, depth?: number): Promise<ExplorerView>;
  getRecommendations(scanId: number, offset: number, limit: number): Promise<RecommendationsPage>;
  getSettings(): Promise<SettingsDto>;
  setSettings(settings: Settings): Promise<SettingsDto>;
  deleteLocalData(): Promise<DeleteLocalDataDto>;
  buildPreview(scanId: number, candidateIds: number[]): Promise<PreviewDto>;
  dryRun(planId: string): Promise<CleanReportDto>;
  runCleanup(
    planId: string,
    candidateIds: number[],
    permanentIds: number[],
  ): Promise<CleanReportDto>;
  cancelCleanup(): Promise<void>;
  confirmUnknownTool(planId: string, toolId: number): Promise<void>;
  emptyRecycleBin(): Promise<EmptiedBinDto>;
  getOplog(offset: number, limit: number): Promise<OplogPage>;
  exportOplog(): Promise<ExportDto>;
  getCleanupBusy(): Promise<boolean>;
  onScanProgress(handler: (event: ProgressEvent) => void): Promise<Unlisten>;
  onScanFinished(handler: (event: FinishedEvent) => void): Promise<Unlisten>;
}
