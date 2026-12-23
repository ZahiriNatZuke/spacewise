// Contract of the Rust IPC layer (src-tauri/src/ipc). Field names are the ones serde writes
// (snake_case); command arguments are camelCase because Tauri converts them. No cleanup command
// takes a path, a pattern, a hash or a rule flag: they take ids only (REQ-057).

import type { Language } from '../i18n/languages';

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
  | 'UnsupportedInPortable'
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
  'UnsupportedInPortable',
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
  class: 'fixed' | 'removable' | 'network';
  /**
   * Removable drive with an active Recycle Bin: its `seguro`/`revisar` file rules can act after a
   * native confirmation that names the drive (REQ-098). Always false otherwise.
   */
  recycle_bin: boolean;
  /**
   * It can be scanned: NTFS on fixed drives, any file system on a removable or network drive,
   * never a cloud virtual drive (REQ-087, REQ-098, REQ-099).
   */
  scannable: boolean;
  /** Virtual drive of a cloud client: listed as «Nube», never scanned (REQ-087). */
  cloud?: CloudDrive;
  total_bytes: number;
  free_bytes: number;
  /** Volume label («Windows», «Datos»). Omitted when the volume has none. */
  label?: string;
  /** File system (`NTFS`, `exFAT`...). Omitted when it cannot be read. */
  filesystem?: string;
  /**
   * Kind of storage, for display only. The backend always sends it; optional in the type only so
   * hand-made fixtures keep compiling: read it with `?? 'unknown'`.
   */
  media?: DriveMedia;
}

export type DriveMedia = 'nvme' | 'ssd' | 'hdd' | 'removable' | 'network' | 'unknown';

export type CloudDrive = 'google_drive';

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
  /** Protected zone (REQ-018, REQ-030): drawn with a lock, no actions. Always sent. */
  protected: boolean;
  /**
   * Matches one of the user's exclusions (REQ-097): measured, never proposed for cleaning.
   * Omitted by the backend when false.
   */
  excluded?: boolean;
  /** Tier of the protected zone (REQ-089). Omitted when the node is not protected. */
  tier?: ProtectedTier;
  /** A System root lies below (REQ-091): no expert action. Omitted by the backend when false. */
  contains_system?: boolean;
  /** Categories with 1 % or more of a folder, most first. Omitted when fewer than two. */
  inside?: Category[];
}

/** Tier of a protected zone (REQ-089): `system` never has actions, `user_data` only in expert mode. */
export type ProtectedTier = 'system' | 'user_data';

/**
 * Bytes of the files of the whole scan per category, in the order of the first eight bar
 * segments (games, apps, system, dev, other, cache, personal, cloud).
 */
export interface CategoryBytes {
  logical: number[];
  on_disk: number[];
}

export interface ExplorerView {
  version: number;
  root: NodeView;
  /** Only in the view of the scan root: the bar of the Summary counts each file in its category. */
  category_bytes?: CategoryBytes;
}

export type Risk = 'seguro' | 'revisar' | 'peligroso';
export type Method = 'command' | 'delete' | 'recycle';
export type InformativeReason =
  'removable_volume' | 'network_volume' | 'requires_admin' | 'dangerous';

/**
 * `ready`: administrator actions can be offered. `missing`: there is no helper next to the app.
 * `open_folder`: other accounts of the PC can write the folder of the app (or its volume has no
 * permissions), so nothing is ever started with administrator rights from there.
 */
export type ElevationStatus = 'ready' | 'missing' | 'open_folder';

export type ElevatedResultKind = 'done' | 'partial' | 'nothing' | 'in_use' | 'failed' | 'cancelled';

/** Outcome of one rule run with administrator permissions (the unit is the rule). */
export interface ElevatedRuleResultDto {
  rule_id: string;
  result: ElevatedResultKind;
  freed_bytes: number;
  deleted: number;
  kept: number;
  failed: number;
  error_code?: number;
}

export interface ElevatedReportDto {
  items: ElevatedRuleResultDto[];
  /** What the helper says it deleted. */
  freed_bytes: number;
  /** What the drive won, measured. */
  gain: GainDto;
}

export interface ActionabilityDto {
  kind: 'executable' | 'guide' | 'informative' | 'elevated';
  /** Only for `informative`. */
  reason?: InformativeReason;
}

export interface CandidateDto {
  id: number;
  rule_id: string;
  /** Rule name from its definition (use `pickLocalized`); omitted if the rule is unknown. */
  name_es?: string;
  name_en?: string;
  /** What the user loses by cleaning this up, from the rule (use `pickLocalized`). */
  loss_es?: string;
  loss_en?: string;
  /** One short sentence about what the rule is (use `pickLocalized`); omitted if the rule has none. */
  desc_es?: string;
  desc_en?: string;
  /**
   * Category of the folder in the scanned tree: the colour of the bar segment it belongs to. The
   * backend always sends it; optional in the type only so hand-made fixtures keep compiling: read
   * it with `?? 'other'`.
   */
  category?: Category;
  /** The rule has a Windows Settings page: show the button and call `openSettings(id)`. */
  has_settings_action: boolean;
  /** Only `guide` candidates: the rule's command text to copy, never run (REQ-022). */
  guide_text?: string;
  /** What the person does by hand, plain text never offered to copy (use `pickLocalized`). */
  steps_es?: string;
  steps_en?: string;
  /** Only `informative` candidates: the official action as text to copy (REQ-022). */
  official_action?: string;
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
  /** The path is in a protected zone (REQ-018): offer no action on it. Always sent. */
  protected: boolean;
  nested_in?: number;
}

export interface DisabledRuleDto {
  id: string;
  reason: string;
  /** Marker whose missing folder disabled the rule: the screen offers «Elegir carpeta» (REQ-020). */
  marker?: string;
}

/** A protected folder or file of the scanned tree, measured but never actionable (REQ-018). */
export interface ProtectedZoneDto {
  node_id: NodeId;
  /** Last component of the path, as found on disk. */
  name: string;
  path: string;
  /** Friendly name of the well-known zones («Carpeta de Windows»); use `name` when absent. */
  name_es?: string;
  name_en?: string;
  on_disk: number;
  logical: number;
  is_dir: boolean;
}

export interface RecommendationsPage {
  scan_id: number;
  total: number;
  offset: number;
  total_freeable_bytes: number;
  items: CandidateDto[];
  /**
   * Protected folders of the tree with their size, largest first (rows with a lock). The backend
   * always sends it; optional in the type only so hand-made fixtures keep compiling.
   */
  protected_zones?: ProtectedZoneDto[];
  disabled: DisabledRuleDto[];
  rules_note?: string;
  /**
   * Only for a saved scan loaded from disk (REQ-083): when that scan ended. The recommendations
   * are estimates from it and cannot be acted on (REQ-084).
   */
  estimated_from_ms?: number;
}

/** Settings file contents (format version 7): markers, switches and exclusions. */
export interface Settings {
  version: number;
  markers: Record<string, string>;
  /** Check for updates at start (REQ-052); off means no network request (REQ-048). */
  updates_enabled: boolean;
  /** Interface language, kept in the backend and shared with the CLI (its toasts use it). */
  language: Language;
  /** Colour scheme: follow Windows or force one (REQ-017). */
  theme: 'system' | 'light' | 'dark';
  /** Colour for links and selection: ours or the one of Windows (REQ-009). */
  accent: 'spacewise' | 'windows';
  /** Permission to send crash reports (REQ-013). */
  crash_reports: CrashPermission;
  /** Window material the user asked for (REQ-017). */
  material: Material;
  /**
   * User exclusions (REQ-097): up to 100 absolute patterns with `*`, `?`, `**` and known
   * variables such as `%LOCALAPPDATA%`. Saved in normalized form; they only add protection.
   */
  exclusions: string[];
  /** The welcome was shown and closed: it never comes back. A new install starts with `false`. */
  welcome_seen: boolean;
}

export type Material = 'solid' | 'mica' | 'acrylic';

/** What Windows allows right now (`AppearanceDto` in appearance.rs). */
export interface AppearanceDto {
  /** Accent colour of Windows as `#rrggbb`. */
  accent: string | null;
  /** Material really applied to the window. */
  material: Material;
  /** Why no material can be applied. */
  blocked: 'windows' | 'transparency' | 'contrast' | null;
}

export interface AboutDto {
  version: string;
  install: 'installed' | 'portable';
  windows_build: number;
  arch: string;
}

/** Pages the app may open. The UI sends the name; the backend owns the address (REQ-011). */
export type LinkId =
  | 'repo'
  | 'bug'
  | 'idea'
  | 'license'
  | 'privacy_es'
  | 'privacy_en'
  | 'signing_es'
  | 'signing_en'
  | 'security_es'
  | 'security_en';

export type CrashPermission = 'ask' | 'always' | 'never';
export type CrashAnswer = 'once' | 'always' | 'never';
export type UiCrashKind = 'render' | 'error' | 'rejection';

export interface CrashReportDto {
  id: string;
  kind: 'panic' | 'startup' | 'ui';
  /** The exact JSON that would be sent, indented. */
  payload: string;
}

export interface CrashReportsDto {
  /** This build knows where to send reports; otherwise the feature does not exist. */
  available: boolean;
  permission: CrashPermission;
  /** `false`: the choice could not be written and holds for this session only. */
  saved: boolean;
  reports: CrashReportDto[];
}

/** One completed scan of a drive (REQ-086). */
export interface HistoryPointDto {
  /** When the scan ended, in milliseconds since the Unix epoch. */
  taken_at_ms: number;
  capacity: number;
  used: number;
  /** Bytes on disk per category, in the order of the first eight bar segments. */
  categories: number[];
}

/** A folder, relative to the drive root, that changed between the two latest scans. */
export interface FolderDeltaDto {
  path: string;
  before: number;
  after: number;
  /** Ids from the first folder down to this one in the scan `scan_id`, if it is still there. */
  nodes?: number[];
}

export interface GrowthDto {
  from_ms: number;
  to_ms: number;
  /** Largest growth first. */
  grew: FolderDeltaDto[];
  /** Largest shrink first. */
  shrank: FolderDeltaDto[];
}

export interface VolumeHistoryDto {
  /** Drive letter, upper case. */
  letter: string;
  /** The scan in memory, when it is of this drive. */
  scan_id?: number;
  /** Oldest first. */
  points: HistoryPointDto[];
  /** Omitted with fewer than two scans. */
  growth?: GrowthDto;
  /** The file did not pass validation; the next scan of the drive starts it again. */
  unreadable?: boolean;
}

/** Answer of `get_scan_history`. */
export interface ScanHistoryDto {
  volumes: VolumeHistoryDto[];
}

/** Result of `pickMarkerFolder`: the folder picked in the native dialog was saved, or not. */
export interface PickedFolderDto {
  picked: boolean;
  settings: SettingsDto;
}

export interface SettingsDto {
  settings: Settings;
  read_only: boolean;
  rejected: string | null;
  /** This copy is portable: hide the scheduling section (REQ-079). */
  portable: boolean;
  /** «Borrar datos locales» leaves `scheduled\` alone; the dialog must say so (REQ-079). */
  keeps_scheduled: boolean;
  /**
   * Scheduled tasks can be created: the installed build, or the portable one with its own data
   * folder on a fixed drive (REQ-100). Shows the scheduling section in a portable copy.
   */
  scheduling: boolean;
}

export interface DeleteLocalDataDto {
  removed_files: number;
  removed_dirs: number;
  failed_count: number;
  failed: string[];
  tasks_removed: number;
  tasks_failed_count: number;
  tasks_failed: string[];
}

export type Verification = 'verified' | 'unknown' | 'untrusted' | 'not_verified' | 'blocked';

export interface PreviewCommandDto {
  command_line: string;
  /** The same command for a person to paste in PowerShell: what «Copiar» copies, never `command_line`. */
  manual_line: string;
  /** Name of the tool (`pnpm`, `npm`...), for the sentences of the screen. */
  tool: string;
  /** Path of the executable that would run. */
  exe: string;
  verification: Verification;
  /** Neutral English text of the reason (log); the screen prefers `reasons`. */
  reason?: string;
  /** The same reason as codes plus parameters, to be translated by the screen. */
  reasons?: ReasonDto[];
  sha256?: string;
}

export interface ReasonDto {
  code: string;
  params: Record<string, string>;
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

/**
 * A chosen candidate left out of the plan. `tool_not_found`: its tool is not on this computer.
 * `excluded_inside` and `protected_inside`: a tool would clean it whole, and something inside
 * is excluded by the person or protected. `missing`: it no longer exists.
 */
export interface PreviewSkippedDto {
  candidate_id: number;
  rule_id: string;
  reason: 'tool_not_found' | 'excluded_inside' | 'protected_inside' | 'missing';
  /** Name of the rule's tool (`pip`, `npm`...); empty when the reason is not about a tool. */
  tool: string;
}

/** A chosen candidate inside the folder of another one of the plan: it goes with it. */
export interface PreviewContainedDto {
  candidate_id: number;
  /** Candidate of the plan that holds it: if that one is not cleaned, neither is this one. */
  inside: number;
}

export interface PreviewDto {
  /** Empty when every chosen candidate was skipped: there is no plan to confirm. */
  plan_id: string;
  items: PreviewItemDto[];
  total_bytes: number;
  /** Chosen candidates left out of the plan, with why. Absent when there are none. */
  skipped?: PreviewSkippedDto[];
  /** Chosen candidates that do not run apart, so a file counts once. Absent when none. */
  contained?: PreviewContainedDto[];
}

/**
 * Root of the result token of a cleanup item, as the engine writes it (`ItemResult::token` in
 * `crates/cleaner/src/dry_run.rs`). The contract test compares this list with Rust's.
 */
export type ItemResultRoot =
  | 'dry_run'
  | 'moved_to_recycle_bin'
  | 'contents_moved_to_recycle_bin'
  | 'freed'
  | 'partially_freed'
  | 'not_recycled'
  | 'unverified'
  | 'skipped'
  | 'rejected'
  | 'failed'
  | 'command_ran'
  | 'command_not_run'
  | 'not_started';

export interface CleanItemDto {
  id: number;
  rule_id: string;
  path: string;
  size_on_disk: number;
  action: 'recycle' | 'permanent_delete' | 'command';
  command_line?: string;
  /** Stable token (`ItemResultRoot`, maybe with `:reason`): `moved_to_recycle_bin`, `freed`, `dry_run`, ... */
  result: string;
  /** The package changed after the check: the run is untrusted a posteriori (REQ-074). */
  untrusted_after?: string;
  /** Only `contents_moved_to_recycle_bin`: entries sent to the bin, left in place, not taken. */
  contents_recycled?: number;
  /** Also `freed`: what stayed on purpose (recent, protected or in the cloud). */
  contents_kept?: number;
  /** Only `contents_moved_to_recycle_bin`, when the scan could measure it: bytes sent. */
  contents_bytes?: number;
  /** Also `partially_freed`: what could not be deleted. */
  contents_failed?: number;
  /** Why a command did not run, as codes to translate. Absent when there are none. */
  reasons?: ReasonDto[];
  /** Why it was skipped, refused or failed, as the log writes it (`InUse`, `win32=5`). */
  detail?: string;
  /** How much its drive's free space grew while it ran: the exact figure of a tool. Absent when it could not be measured. */
  disk_freed?: number;
  /** Sent to the Recycle Bin, but Windows deleted it for good: it did not fit in the bin. */
  bin_overflowed: boolean;
}

/** Event: an item of the running cleanup starts. */
export const CLEANUP_PROGRESS_EVENT = 'cleanup://progress';

export interface CleanupProgressEvent {
  plan_id: string;
  /** Items already finished: the one that starts is number `done + 1`. */
  done: number;
  total: number;
  /** Id inside the plan of the item that starts. */
  id: number;
  rule_id: string;
  /** The item that just finished, with its result and exact figure: the screen lists it live. */
  finished?: CleanItemDto;
}

/** Event: what the tool of the running item prints. */
export const CLEANUP_OUTPUT_EVENT = 'cleanup://output';

export interface CleanupOutputEvent {
  plan_id: string;
  /** Id inside the plan of the item whose tool runs. */
  id: number;
  /** Its last lines, oldest first: the whole tail each time. Text of another program: untrusted. */
  lines: string[];
  /** How much its drive's free space grew since it started. Absent when it could not be measured. */
  freed?: number;
}

/** What the drive won, read from its free space before and after. */
export interface GainDto {
  /**
   * `none`: nothing was deleted for good. `measured`: the free space grew by `bytes`.
   * `estimated`: not measured; `bytes` is the size of what was deleted for good. `unknown`: not
   * measured, and what was freed has no known size (a tool, or a folder deleted only in part).
   */
  kind: 'none' | 'measured' | 'estimated' | 'unknown';
  bytes: number;
  /** Not measured, and a tool or a partial delete freed more than `bytes` says. */
  incomplete: boolean;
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
  gain: GainDto;
}

/** A file behind the figure of an item of the plan (or a whole folder that stays). */
export interface PlanFileDto {
  /** Folder inside the item, `''` for the item itself. */
  folder: string;
  name: string;
  dir: boolean;
  /** Bytes it adds to the figure. */
  bytes: number;
  /**
   * Why it adds nothing. `shared`: another name of the file stays outside what is cleaned;
   * `same_file`: another name already has its bytes. `recent`: created or written in the last
   * hours, so a program may still be using it.
   */
  why?: 'protected' | 'excluded' | 'recent' | 'cloud' | 'unreadable' | 'shared' | 'same_file';
}

export interface PlanFilesPage {
  /** When the scan the list comes from ended. */
  scanned_at_ms: number;
  total: number;
  bytes: number;
  unreadable: number;
  /** Rows that match the search (all of them without one), and their bytes. */
  matched: number;
  matched_bytes: number;
  offset: number;
  items: PlanFileDto[];
}

/** A tool the user allowed. */
export interface ApprovedToolDto {
  id: string;
  /** Where it was when it was allowed; absent for permissions given before the 0.4. */
  path?: string;
  approved_at_ms?: number;
}

/** What the Recycle Bin of a drive holds. */
export interface RecycleBinDto {
  bytes: number;
  items: number;
  /**
   * Most the bin holds, in bytes (0.4.1). Past it Windows deletes for good, without asking, the
   * oldest items, also ones just sent. Absent when Windows keeps no value for it.
   */
  capacity?: number;
}

/** What left the Recycle Bin of a drive, and what the drive won. */
export interface EmptiedBinDto {
  bytes: number;
  items: number;
  gain: GainDto;
}

/** One JSON Lines record of the operations log, as written. */
export type OplogRecord = Record<string, unknown>;

/** One cleanup, or all those of one day for the lines written before 0.4. */
export interface OplogRun {
  /** Id of the run; for a day, its local date (`YYYY-MM-DD`), empty when the time is not valid. */
  id: string;
  day: boolean;
  /** Newest first. */
  records: OplogRecord[];
  /** Lines left out because the entry is too big. Absent when none. */
  omitted?: number;
}

/** Counts cleanups, not lines: a cleanup is never split between pages. */
export interface OplogPage {
  total: number;
  offset: number;
  /** Offset of the next page; omitted in the last one. */
  next?: number;
  runs: OplogRun[];
  /** Names of the rules in `runs`; a rule this version no longer has is missing. */
  rules: RuleNameDto[];
}

export interface RuleNameDto {
  rule_id: string;
  name_es: string;
  name_en: string;
}

export interface ExportDto {
  exported: boolean;
  lines: number;
}

export interface TopDto {
  name: string;
  allocated_bytes: number;
  category: Category;
}

/** Payload of `scan://progress`. */
export interface ProgressEvent {
  scan_id: number;
  entries: number;
  directories: number;
  logical_bytes: number;
  allocated_bytes: number;
  access_denied: number;
  /**
   * Allocated bytes of the files found so far per category, in bar order (games, apps, system,
   * dev, other, cache, personal, cloud).
   */
  categories: number[];
  elapsed_ms: number;
  top: TopDto[];
  done: boolean;
  cancelled: boolean;
  /**
   * Folder being read («Leyendo D:\Juegos\...»), sampled about every 500 ms. Omitted in the
   * first and the final events.
   */
  current_path?: string;
  /**
   * After the walk (`done`): the step of the work that remains before the result. Several events
   * with `done` may come; the counters stay those of the walk.
   */
  finalizing?: FinalizingDto;
}

/** Steps after the walk: the tree, the rules, the protected entries inside, the sizes. */
export type FinalStep = 'tree' | 'rules' | 'protected' | 'sizes';

/** Where the work after the walk is; `total` is 0 when the step has no count. */
export interface FinalizingDto {
  step: FinalStep;
  done: number;
  total: number;
}

export type ScanOutcome = 'completed' | 'cancelled' | 'failed';

/** Payload of `scan://finished`. */
export interface FinishedEvent {
  scan_id: number;
  outcome: ScanOutcome;
  message?: string;
  entries: number;
  /** Files among the entries (0 unless completed). */
  files: number;
  /** How long the scan took, rules included, in milliseconds. */
  elapsed_ms: number;
  /** When the scan ended, in milliseconds since the Unix epoch: format it in local time. */
  finished_at_ms: number;
  /** Read with administrator permissions; `false` when the normal scan stood in. */
  elevated: boolean;
  /**
   * Only on a failed scan with a cause the person can act on: `drive_gone`, the drive stopped
   * answering or was removed while it was read.
   */
  reason?: 'drive_gone';
}

/**
 * Payload of `scan://saved`: after `scan://finished` of a completed scan, once its saved file and
 * its history point were written in the background (REQ-082, REQ-086).
 */
export interface SavedEvent {
  scan_id: number;
  /**
   * Only when the scan could not be saved to disk (REQ-082): `disk_full` or `failed`. The previous
   * saved scan of the drive is kept.
   */
  save_error?: 'disk_full' | 'failed';
}

/**
 * Payload of `scan://recommendations`: the exclusions changed in Settings and the candidates of
 * the tree in memory were computed again without a new scan (REQ-097). Candidate ids are positions
 * in the list, so they moved: `ids[old]` is the new id of each old one, `null` when it left the
 * list. Stored previews are gone (their `plan_id` is refused).
 */
export interface RecommendationsChangedEvent {
  scan_id: number;
  ids: (number | null)[];
}

/** The saved scan of one drive, read from its header (`SavedScanDto` in ipc/saved.rs). */
export interface SavedScanDto {
  letter: string;
  finished_at_ms: number;
  elapsed_ms: number;
  entries: number;
  files: number;
  logical_bytes: number;
  allocated_bytes: number;
  category_bytes: CategoryBytes;
  /** Capacity and free space of the volume when it was scanned. */
  total_bytes: number;
  free_bytes: number;
  /** Size of the saved file. */
  file_bytes: number;
  /** Bytes deleted or sent to the Recycle Bin on this drive after the scan. */
  cleaned_bytes: number;
  /** How many cleanups that was: a tool does not say how many bytes it freed. */
  cleaned_items: number;
}

/** What was cleaned after the scan in memory ended (`CleanedSinceDto` in ipc/cleaned.rs). */
export interface CleanedSinceDto {
  scan_id: number;
  /** Candidates already cleaned (ids of `get_recommendations`). */
  ids: number[];
  bytes: number;
  /** Bytes deleted for good per category, in the order of the first eight segments of the bar. */
  freed_by_category: number[];
}

/** Answer of `load_saved_scan`: the id to read the tree with. */
export interface LoadedScanDto {
  scan_id: number;
  /** `false` when the drive's live scan of this session was already in memory. */
  read_only: boolean;
  finished_at_ms: number;
  /** Read with administrator permissions. */
  elevated: boolean;
}

/** What the saved scans take on disk (or what was deleted). */
export interface SavedScansSizeDto {
  files: number;
  bytes: number;
}

export const PROGRESS_EVENT = 'scan://progress';
export const FINISHED_EVENT = 'scan://finished';
export const SAVED_EVENT = 'scan://saved';
export const RECOMMENDATIONS_EVENT = 'scan://recommendations';
export const APPEARANCE_EVENT = 'appearance://changed';
export const CRASH_EVENT = 'crash://pending';
export const UPDATE_PROGRESS_EVENT = 'update://progress';

export type UpdatePhase = 'downloading' | 'installing';

/** Progress of an update the person accepted; the first one arrives once they said yes. */
export interface UpdateProgressEvent {
  phase: UpdatePhase;
  received: number;
  /** Size of the package, when the server says it. */
  total: number | null;
}

export type TaskMode = 'scan_only' | 'clean';
/**
 * `started`: the run began and has not written how it ended. It is still running or Windows
 * stopped it; the window tells which from `started_utc` and the time limit of a task.
 */
export type TaskOutcome = 'scanned' | 'cleaned' | 'skipped' | 'invalid' | 'failed' | 'started';
export type Weekday =
  'monday' | 'tuesday' | 'wednesday' | 'thursday' | 'friday' | 'saturday' | 'sunday';

/** Frequency and local time of a scheduled task (REQ-071). */
export type ScheduleDto =
  | { kind: 'daily'; hour: number; minute: number }
  | { kind: 'weekly'; days: Weekday[]; hour: number; minute: number };

/** Relative brake per rule (REQ-068). */
export interface BrakeDto {
  enabled: boolean;
  factor: number;
  min_bytes: number;
  runs: number;
}

/** What the UI sends to create or replace a task; the backend validates everything. */
export interface ScheduledInput {
  /** Drive letter to scan (`C`); never a path (REQ-057). */
  drive: string;
  /** Absent: «solo escanear y avisar». */
  mode?: TaskMode;
  /** Ids of `seguro` rules. */
  rules?: string[];
  /** Absent: 3x, 1 GiB, last 5 runs, on. */
  brake?: BrakeDto;
  /** Bytes per rule shown by the preview: the reference of the first run. */
  preview_bytes?: Record<string, number>;
  /**
   * Id of the preview (`build_preview` of the live scan) the user saw for the chosen rules.
   * Required in «clean» mode: the backend turns its items into the approved set of the task.
   */
  plan_id?: string;
  schedule: ScheduleDto;
}

/** What a «clean» task may clean: the items and bytes of the preview approved when saving it. */
export interface ApprovalDto {
  items: number;
  bytes: number;
}

export interface ScheduledDto {
  id: string;
  mode: TaskMode;
  target: string;
  rules: string[];
  brake: BrakeDto;
  preview_bytes: Record<string, number>;
  /**
   * `null` for «solo escanear» and for a «clean» task of an earlier version, which cleans nothing
   * until it is saved again.
   */
  approval: ApprovalDto | null;
  /** `null` when the Windows task is missing or unreadable. */
  schedule: ScheduleDto | null;
  /** Next run from the Task Scheduler, local time `YYYY-MM-DDTHH:MM:SS`; `null` when unknown. */
  next_run: string | null;
}

export interface TaskResultDto {
  task_id: string;
  started_utc: string;
  mode: TaskMode;
  outcome: TaskOutcome;
  reason: string | null;
  found_bytes: number;
  moved_to_recycle_bin_bytes: number;
  items_total: number;
  items_done: number;
  items_skipped: number;
  rules: { rule_id: string; bytes: number }[];
  braked: { rule_id: string; planned_bytes: number; reference_bytes: number }[];
  warnings: string[];
  log_ref: string | null;
  lock_was_abandoned: boolean;
  /** The user already saw this result (`markScheduledResultSeen`); a newer run is unseen. */
  seen: boolean;
}

/** Provider of a sync root (`SyncRootDto.provider`). */
export type CloudProvider = 'onedrive' | 'google_drive' | 'dropbox' | 'icloud' | 'box' | 'other';

/** One registered sync root (REQ-087). */
export interface SyncRootDto {
  id: number;
  provider: CloudProvider;
  /** Name the provider registered («OneDrive - Personal»). */
  name: string;
  path: string;
  /** The folder could be walked: the sizes are real. */
  measured: boolean;
  /** Bytes on the disk of the files whose content is local. */
  local_bytes: number;
  /** Logical bytes of the files that are only in the cloud. */
  online_only_bytes: number;
  /** Bytes on the disk of the files marked «Mantener siempre en este dispositivo». */
  pinned_bytes: number;
  files: number;
  online_only_files: number;
  /** The provider frees up space on request (REQ-088). */
  can_free_up: boolean;
}

/** Content cache of Google Drive for desktop. */
export interface DriveFsDto {
  /** Letter of the drive the cache is on (`C`); empty when unknown. */
  drive: string;
  content_cache_bytes: number;
  total_bytes: number;
  accounts: number;
}

/** Answer of `get_cloud_storage`. */
export interface CloudStorageDto {
  roots: SyncRootDto[];
  /** Omitted when Google Drive for desktop is not installed for this user. */
  drivefs?: DriveFsDto;
}

/** One folder of the «Liberar espacio» list. */
export interface FreeUpGroupDto {
  id: number;
  /** Name of the sync root it belongs to. */
  root: string;
  folder: string;
  bytes: number;
  files: number;
}

/** Answer of `get_free_up`: folders whose files can be freed up, largest first (REQ-088). */
export interface FreeUpDto {
  scan_id: number;
  groups: FreeUpGroupDto[];
  total_bytes: number;
  total_files: number;
  /** More folders than listed: the smallest were left out. */
  truncated: boolean;
}

/** Answer of `run_free_up`. */
export interface FreeUpReportDto {
  /** Files whose local copy the sync client was asked to drop. */
  requested: number;
  requested_bytes: number;
  /** Bytes the disk has actually freed so far. */
  freed_bytes: number;
  /** Requested files the sync client has not freed yet. */
  pending: number;
  /** Files left alone because they changed since the list. */
  skipped: number;
  failed: number;
}

/** Scheduled tasks whose CLI is gone: the portable folder was moved (REQ-100). */
export interface StaleTasksDto {
  count: number;
}

export type Unlisten = () => void;

/** The whole surface the UI uses. The real client and the mock both implement it. */
// ---- expert mode and duplicates (REQ-089 to REQ-091, REQ-095, REQ-096) ---------------------

/** What happened to one item of `expert_recycle` or `recycle_duplicates`. */
export interface ManualItemDto {
  node_id: NodeId;
  path: string;
  size_on_disk: number;
  /** Stable token (`ItemResultRoot`, maybe with `:reason`): `moved_to_recycle_bin`, `contents_moved_to_recycle_bin`, `skipped`, ... */
  result: string;
  contents_recycled?: number;
  contents_kept?: number;
  contents_failed?: number;
  /** Bytes of the scan that stayed inside the folder on purpose (protected, excluded, cloud). */
  kept_bytes: number;
  /** Bytes of the scan that stayed because the Recycle Bin did not take them. */
  failed_bytes: number;
}

export interface ManualReportDto {
  items: ManualItemDto[];
  cancelled: boolean;
  lock_was_abandoned: boolean;
  log_errors: number;
  /** In the Recycle Bin, not free until it is emptied; what stayed inside a folder is not counted. */
  moved_to_recycle_bin_bytes: number;
  /** Bytes left in place on purpose inside the folders of the order (excluded or protected). */
  kept_bytes: number;
}

export const DUPLICATES_PROGRESS_EVENT = 'duplicates://progress';

export interface DuplicatesProgressEvent {
  scan_id: number;
  phase: 'sizes' | 'partial' | 'full';
  files_done: number;
  files_total: number;
  bytes_done: number;
  bytes_total: number;
}

export interface DuplicateCopyDto {
  node_id: NodeId;
  path: string;
  on_disk: number;
  /** Last write, ms since 1970 (UTC). */
  modified_ms: number;
  /** `user_data`: protected personal data, removable only with expert mode. */
  tier?: ProtectedTier;
}

export interface DuplicateGroupDto {
  size: number;
  recoverable: number;
  /** Oldest first. */
  copies: DuplicateCopyDto[];
}

export interface DuplicatesSkippedDto {
  cloud: number;
  system: number;
  hardlinks: number;
  reparse: number;
  excluded: number;
  unreadable: number;
}

export interface DuplicatesDto {
  search_id: number;
  scan_id: number;
  min_size: number;
  groups: DuplicateGroupDto[];
  groups_dropped: number;
  recoverable: number;
  skipped: DuplicatesSkippedDto;
  cancelled: boolean;
}

/** Copies of one group to recycle, by index into the answer of `find_duplicates`. */
export interface DuplicateSelection {
  group: number;
  copies: number[];
}

export interface IpcApi {
  listDrives(): Promise<DriveDto[]>;
  startScan(letter: string): Promise<ScanStarted>;
  /** Same as `startScan`, with administrator permissions (Windows asks for them). */
  startScanElevated(letter: string): Promise<ScanStarted>;
  /**
   * Map of a cloud virtual drive: names and sizes only, nothing is downloaded. `getNode` reads it
   * by its id; it cannot be cleaned, is not saved, and the scan in memory stays.
   */
  startCloudScan(letter: string): Promise<ScanStarted>;
  /** The helper that runs administrator actions exists next to the app and can be started. */
  elevationAvailable(): Promise<boolean>;
  /** Why administrator actions can or cannot be offered. */
  elevationStatus(): Promise<ElevationStatus>;
  /** Runs the rules of these `elevated` candidates; Windows asks for permission first. */
  runElevatedRules(scanId: number, candidateIds: number[]): Promise<ElevatedReportDto>;
  cancelScan(scanId: number): Promise<void>;
  /**
   * With `small`, the children of the node are the ones the map groups as «small items»
   * (largest first, up to 200, each as a leaf), so they can be listed and opened.
   */
  getNode(scanId: number, nodeId: NodeId, depth?: number, small?: boolean): Promise<ExplorerView>;
  getRecommendations(scanId: number, offset: number, limit: number): Promise<RecommendationsPage>;
  getSettings(): Promise<SettingsDto>;
  setSettings(settings: Settings): Promise<SettingsDto>;
  /** Rust opens the native folder picker and saves the folder as the marker's value (REQ-020). */
  pickMarkerFolder(marker: string): Promise<PickedFolderDto>;
  deleteLocalData(): Promise<DeleteLocalDataDto>;
  buildPreview(scanId: number, candidateIds: number[]): Promise<PreviewDto>;
  /** Files of an item that goes to the bin or is deleted; `query` is literal text. */
  getPlanFiles(
    planId: string,
    itemId: number,
    query: string,
    offset: number,
    limit: number,
  ): Promise<PlanFilesPage>;
  dryRun(planId: string): Promise<CleanReportDto>;
  runCleanup(
    planId: string,
    candidateIds: number[],
    permanentIds: number[],
  ): Promise<CleanReportDto>;
  cancelCleanup(): Promise<void>;
  confirmUnknownTool(planId: string, toolId: number): Promise<void>;
  /** `Failed` when the list cannot be read: never shown as empty. */
  listApprovedTools(): Promise<ApprovedToolDto[]>;
  revokeApprovedTool(approvalId: string): Promise<void>;
  /** Size of the Recycle Bin of a drive; `null` when it has none or it cannot be read. */
  getRecycleBin(letter: string): Promise<RecycleBinDto | null>;
  /** Empties the bin of that drive and no other, after a native confirmation that names it. */
  emptyRecycleBin(letter: string): Promise<EmptiedBinDto>;
  /** Cleanups, newest first; with `letter`, only what touched that drive. */
  getOplog(letter: string | null, offset: number, limit: number): Promise<OplogPage>;
  exportOplog(): Promise<ExportDto>;
  getCleanupBusy(): Promise<boolean>;
  /** Opens the Windows Settings page of the candidate's rule; the backend picks the page. */
  openSettings(candidateId: number): Promise<void>;
  /** Portable only: opens the releases page in the browser (fixed URL, no argument). */
  openReleasesPage(): Promise<void>;
  /** Opens the Recycle Bin in Windows Explorer (fixed target, no argument). */
  openRecycleBin(): Promise<void>;
  /** Opens the storage page of the provider of that cloud virtual drive. */
  openCloudStorage(letter: string): Promise<void>;
  /**
   * Shows a folder or file of the scan in Windows Explorer, selected. Sends ids, never a path: the
   * backend resolves it from the tree of that scan.
   */
  openInExplorer(scanId: number, nodeId: NodeId): Promise<void>;
  /** The first frame with content is painted: the backend shows the window (no argument). */
  appReady(): Promise<void>;
  listScheduled(): Promise<ScheduledDto[]>;
  createScheduled(input: ScheduledInput): Promise<ScheduledDto>;
  updateScheduled(taskId: string, input: ScheduledInput): Promise<ScheduledDto>;
  deleteScheduled(taskId: string): Promise<void>;
  getScheduledResult(taskId: string): Promise<TaskResultDto | null>;
  /** Marks the latest result of the task as seen. `NotFound` when it has none. */
  markScheduledResultSeen(taskId: string): Promise<void>;
  /** Asks GitHub Releases (Rust makes the request) unless the Settings switch is off (REQ-052). */
  checkForUpdate(): Promise<UpdateInfoDto>;
  /**
   * Asks in a native dialog, then downloads and installs (installed build) or downloads, verifies
   * and stages the portable zip for the next start; `Cancelled` if the user says no.
   */
  installUpdate(): Promise<void>;
  /** The saved scan of every mounted drive that has one (REQ-083). */
  listSavedScans(): Promise<SavedScanDto[]>;
  /** What was already cleaned since the scan in memory, read from the operations log. */
  getCleanedSince(scanId: number): Promise<CleanedSinceDto>;
  /**
   * Loads the saved scan of a drive into the single tree slot (REQ-041): the tree in memory is
   * dropped. `NotFound` when there is none or it failed its checks (it is then discarded).
   */
  loadSavedScan(letter: string): Promise<LoadedScanDto>;
  getSavedScansSize(): Promise<SavedScansSizeDto>;
  /** Deletes every saved scan (REQ-085); a saved tree in memory goes too. */
  deleteSavedScans(): Promise<SavedScansSizeDto>;
  /** Digests kept after each completed scan, per drive (REQ-086). */
  getScanHistory(): Promise<ScanHistoryDto>;
  /** Expert mode as the backend holds it: off at every start of the app (REQ-090). */
  getExpertMode(): Promise<boolean>;
  /** Turning it on opens a native confirmation; `Cancelled` if not accepted. Off never asks. */
  setExpertMode(on: boolean): Promise<boolean>;
  /**
   * Sends nodes of the live scan to the Recycle Bin (REQ-091): ids only, at most 50; the backend
   * resolves the paths and asks in a native dialog. `Cancelled` if the user says no.
   */
  expertRecycle(scanId: number, nodeIds: NodeId[]): Promise<ManualReportDto>;
  /** Searches the live scan for duplicates; resolves when it ends or is cancelled (REQ-095). */
  findDuplicates(scanId: number, minSize: number): Promise<DuplicatesDto>;
  cancelDuplicates(): Promise<void>;
  /** Recycles chosen copies of the last search; one copy of each group always stays (REQ-096). */
  recycleDuplicates(
    scanId: number,
    searchId: number,
    selections: DuplicateSelection[],
  ): Promise<ManualReportDto>;
  /** Each item of the running cleanup, before it starts. */
  onCleanupProgress(handler: (event: CleanupProgressEvent) => void): Promise<Unlisten>;
  onCleanupOutput(handler: (event: CleanupOutputEvent) => void): Promise<Unlisten>;
  onDuplicatesProgress(handler: (event: DuplicatesProgressEvent) => void): Promise<Unlisten>;
  /** Sync roots and the Google Drive cache, measured now (REQ-087). */
  getCloudStorage(): Promise<CloudStorageDto>;
  /** The «Liberar espacio» list of the live scan (REQ-088). `NoScan` without a live scan. */
  getFreeUp(scanId: number): Promise<FreeUpDto>;
  /** Frees up the chosen folders after a native confirmation; `Cancelled` if the user says no. */
  runFreeUp(scanId: number, groupIds: number[]): Promise<FreeUpReportDto>;
  /** Portable only: tasks that point at a CLI that is no longer there (REQ-100). */
  getStaleTasks(): Promise<StaleTasksDto>;
  onScanProgress(handler: (event: ProgressEvent) => void): Promise<Unlisten>;
  onScanFinished(handler: (event: FinishedEvent) => void): Promise<Unlisten>;
  /** A completed scan finished writing its saved file and history point (after `finished`). */
  onScanSaved(handler: (event: SavedEvent) => void): Promise<Unlisten>;
  /** The recommendations in memory were computed again with new exclusions (REQ-097). */
  onRecommendationsChanged(
    handler: (event: RecommendationsChangedEvent) => void,
  ): Promise<Unlisten>;
  getAppearance(): Promise<AppearanceDto>;
  onAppearanceChanged(handler: (event: AppearanceDto) => void): Promise<Unlisten>;
  getAbout(): Promise<AboutDto>;
  openLink(link: LinkId): Promise<void>;
  getCrashReports(): Promise<CrashReportsDto>;
  /** Answers for the reports shown, by id (REQ-013). */
  answerCrashReports(answer: CrashAnswer, ids: string[]): Promise<CrashReportsDto>;
  setCrashPermission(permission: CrashPermission): Promise<CrashReportsDto>;
  /** The UI failed. Only the kind travels, never the text of the error (REQ-012). */
  recordUiCrash(kind: UiCrashKind): Promise<void>;
  onCrashPending(handler: (event: CrashReportsDto) => void): Promise<Unlisten>;
  onUpdateProgress(handler: (event: UpdateProgressEvent) => void): Promise<Unlisten>;
}

/** What `check_for_update` found (`UpdateInfoDto` in updater_ipc.rs). `failed` is not an error. */
export type UpdateStatus = 'disabled' | 'up_to_date' | 'available' | 'failed';

export interface UpdateInfoDto {
  status: UpdateStatus;
  version: string | null;
  notes: string | null;
  /** The portable build only warns: it never installs (REQ-079). */
  portable: boolean;
  /** Compiled link to the releases page, only for the portable build with an update. */
  releases_url: string | null;
  /**
   * The portable build can download and stage this update itself: the release carries a signed
   * portable zip (REQ-101). The executables are swapped at the next start.
   */
  portable_package: boolean;
  message: string | null;
}
