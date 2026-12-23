// Contract test, TypeScript side. The files in `__contract__/` are written by the Rust test
// `ipc::tests::contract` from the real serde DTOs. Here each one is checked against a schema
// whose keys are forced by the compiler to be exactly the keys of the type in `types.ts`
// (missing, extra or wrongly optional keys do not compile), and the fixture must have exactly
// those keys at runtime. So a DTO changed on one side only fails here or in `cargo test`.
import { describe, expect, it } from 'vitest';

import type {
  AboutDto,
  AppearanceDto,
  CrashReportDto,
  CrashPermission,
  CrashReportsDto,
  Material,
  ActionabilityDto,
  ApprovalDto,
  BrakeDto,
  CandidateDto,
  CategoryBytes,
  CleanItemDto,
  ApprovedToolDto,
  CleanReportDto,
  CleanupOutputEvent,
  CleanupProgressEvent,
  CloudStorageDto,
  DeleteLocalDataDto,
  DisabledRuleDto,
  DriveDto,
  DriveFsDto,
  DuplicateCopyDto,
  DuplicateGroupDto,
  DuplicatesDto,
  DuplicatesProgressEvent,
  DuplicatesSkippedDto,
  EmptiedBinDto,
  GainDto,
  RecycleBinDto,
  ExplorerView,
  ExportDto,
  FinalizingDto,
  FinalStep,
  FinishedEvent,
  FolderDeltaDto,
  FreeUpDto,
  FreeUpGroupDto,
  FreeUpReportDto,
  GrowthDto,
  HistoryPointDto,
  IpcErrorPayload,
  ManualItemDto,
  ManualReportDto,
  NodeView,
  OplogPage,
  RuleNameDto,
  OplogRun,
  OthersView,
  PreviewCommandDto,
  PreviewContainedDto,
  ReasonDto,
  PlanFileDto,
  PlanFilesPage,
  PreviewDto,
  PreviewItemDto,
  PreviewSkippedDto,
  ProgressEvent,
  ProtectedZoneDto,
  LoadedScanDto,
  RecommendationsChangedEvent,
  RecommendationsPage,
  SavedEvent,
  CleanedSinceDto,
  SavedScanDto,
  SavedScansSizeDto,
  ScanHistoryDto,
  ScanStarted,
  ScheduledDto,
  ScheduledInput,
  ScheduleDto,
  Settings,
  SettingsDto,
  StaleTasksDto,
  SyncRootDto,
  TaskResultDto,
  TopDto,
  UpdateInfoDto,
  UpdatePhase,
  UpdateProgressEvent,
  VolumeHistoryDto,
} from './types';
import {
  ERROR_CODES,
  type Category,
  type CloudDrive,
  type CloudProvider,
  type DriveMedia,
  type ErrorCode,
  type InformativeReason,
  type ItemResultRoot,
  type Method,
  type NodeFlag,
  type ProtectedTier,
  type Risk,
  type ScanOutcome,
  type TaskMode,
  type TaskOutcome,
  type UpdateStatus,
  type Verification,
  type Weekday,
} from './types';
import { isInRecycleBin, resultKind } from '../features/cleanup/cleanup-model';

// ---- schema -------------------------------------------------------------------------------

type Kind =
  | { t: 'number' | 'string' | 'boolean' | 'any' }
  | { t: 'enum'; values: readonly string[] }
  | { t: 'array'; of: Field }
  | { t: 'record'; of: Field }
  | { t: 'object'; shape: Record<string, Field> }
  | { t: 'union'; tag: string; variants: Record<string, Record<string, Field>> };
type Field = Kind & { nullable?: true; optional?: true };
type Req = Field & { optional?: undefined };
type Opt = Field & { optional: true };

/** Every key of `T`, optional ones as `Opt`, required ones as `Req`. */
type Shape<T> = { [K in keyof T]-?: Record<never, never> extends Pick<T, K> ? Opt : Req };

const num: Req = { t: 'number' };
const str: Req = { t: 'string' };
const bool: Req = { t: 'boolean' };
const any: Req = { t: 'any' };
const en = <V extends string>(values: readonly V[]): Req => ({ t: 'enum', values });
const arr = (of: Field): Req => ({ t: 'array', of });
const record = (of: Field): Req => ({ t: 'record', of });
const obj = <T>(shape: Shape<T>): Req => ({ t: 'object', shape: shape as Record<string, Field> });
const nullable = (f: Req): Req => ({ ...f, nullable: true });
const opt = (f: Req): Opt => ({ ...f, optional: true });

// Enum lists. `satisfies` makes the compiler reject a value that is not in the type; the Rust
// side checks the lists against the real enums (`enums.json`), and the test below compares both.
const RISK = ['seguro', 'revisar', 'peligroso'] as const satisfies readonly Risk[];
const FINAL_STEP = ['tree', 'rules', 'protected', 'sizes'] as const satisfies readonly FinalStep[];
const METHOD = ['command', 'delete', 'recycle'] as const satisfies readonly Method[];
const CATEGORY = [
  'games',
  'apps',
  'system',
  'dev',
  'other',
  'cache',
  'personal',
  'cloud',
  'unaccounted',
  'free',
] as const satisfies readonly Category[];
const FLAG = [
  'hardlink',
  'cloud_only',
  'unreadable',
  'not_entered',
  'truncated',
  'compressed',
  'sparse',
] as const satisfies readonly NodeFlag[];
const REASON = [
  'removable_volume',
  'network_volume',
  'requires_admin',
  'dangerous',
] as const satisfies readonly InformativeReason[];
const VERIFICATION = [
  'verified',
  'unknown',
  'untrusted',
  'not_verified',
  'blocked',
] as const satisfies readonly Verification[];
const OUTCOME = ['completed', 'cancelled', 'failed'] as const satisfies readonly ScanOutcome[];
const MODE = ['scan_only', 'clean'] as const satisfies readonly TaskMode[];
const TASK_OUTCOME = [
  'scanned',
  'cleaned',
  'skipped',
  'invalid',
  'failed',
  'started',
] as const satisfies readonly TaskOutcome[];
const UPDATE_PHASE = ['downloading', 'installing'] as const satisfies readonly UpdatePhase[];
const ITEM_RESULT = [
  'dry_run',
  'moved_to_recycle_bin',
  'contents_moved_to_recycle_bin',
  'freed',
  'partially_freed',
  'not_recycled',
  'unverified',
  'skipped',
  'rejected',
  'failed',
  'command_ran',
  'command_not_run',
  'not_started',
] as const satisfies readonly ItemResultRoot[];
const WEEKDAY = [
  'monday',
  'tuesday',
  'wednesday',
  'thursday',
  'friday',
  'saturday',
  'sunday',
] as const satisfies readonly Weekday[];
const UPDATE = [
  'disabled',
  'up_to_date',
  'available',
  'failed',
] as const satisfies readonly UpdateStatus[];
const CLEAN_ACTION = ['recycle', 'permanent_delete', 'command'] as const;
const PREVIEW_ACTION = ['recycle', 'command'] as const;
const KIND = ['executable', 'guide', 'informative'] as const;
const TIER = ['system', 'user_data'] as const satisfies readonly ProtectedTier[];

const brake = obj<BrakeDto>({ enabled: bool, factor: num, min_bytes: num, runs: num });

const schedule: Req = {
  t: 'union',
  tag: 'kind',
  variants: {
    daily: { hour: num, minute: num },
    weekly: { days: arr(en(WEEKDAY)), hour: num, minute: num },
  },
};
// Compile-time guard: the variants above are exactly those of `ScheduleDto`.
const _scheduleKinds: ScheduleDto['kind'][] = ['daily', 'weekly'];
void _scheduleKinds;

const nodeShape: Shape<NodeView> = {
  id: num,
  name: str,
  kind: en(['dir', 'file']),
  category: en(CATEGORY),
  logical: num,
  on_disk: num,
  flags: opt(arr(en(FLAG))),
  // Children have the same shape: the validator resolves this marker by itself.
  children: opt(arr({ t: 'any' })),
  others: opt(obj<OthersView>({ count: num, logical: num, on_disk: num })),
  more: opt(bool),
  protected: bool,
  excluded: opt(bool),
  tier: opt(en(TIER)),
  contains_system: opt(bool),
  inside: opt(arr(en(CATEGORY))),
};

const candidate = obj<CandidateDto>({
  id: num,
  rule_id: str,
  steps_es: opt(str),
  steps_en: opt(str),
  name_es: opt(str),
  name_en: opt(str),
  loss_es: opt(str),
  loss_en: opt(str),
  desc_es: opt(str),
  desc_en: opt(str),
  category: opt(en(CATEGORY)),
  has_settings_action: bool,
  guide_text: opt(str),
  official_action: opt(str),
  node_id: num,
  path: str,
  risk: en(RISK),
  method: en(METHOD),
  regenerates: bool,
  actionability: obj<ActionabilityDto>({ kind: en(KIND), reason: opt(en(REASON)) }),
  preselected: bool,
  permanent_delete_allowed: bool,
  freeable_bytes: num,
  logical_bytes: num,
  files: num,
  shared_files: num,
  cloud_files: num,
  unreadable_files: num,
  from_tree_only: bool,
  protected: bool,
  nested_in: opt(num),
});

const ACCENT = ['spacewise', 'windows'] as const satisfies readonly Settings['accent'][];
const CRASH_REPORTS = ['ask', 'always', 'never'] as const satisfies readonly CrashPermission[];
const CRASH_KIND = ['panic', 'startup', 'ui'] as const satisfies readonly CrashReportDto['kind'][];
const MATERIAL = ['solid', 'mica', 'acrylic'] as const satisfies readonly Material[];
const BLOCKED = ['windows', 'transparency', 'contrast'] as const satisfies readonly NonNullable<
  AppearanceDto['blocked']
>[];

const settings = obj<Settings>({
  version: num,
  markers: record(str),
  updates_enabled: bool,
  language: en(['es', 'en']),
  theme: en(['system', 'light', 'dark']),
  accent: en(ACCENT),
  crash_reports: en(CRASH_REPORTS),
  material: en(MATERIAL),
  exclusions: arr(str),
  welcome_seen: bool,
});

const folderDelta = obj<FolderDeltaDto>({
  path: str,
  before: num,
  after: num,
  nodes: opt(arr(num)),
});

const gain = obj<GainDto>({
  kind: en(['none', 'measured', 'estimated', 'unknown'] as const),
  bytes: num,
  incomplete: bool,
});

const cleanItem = obj<CleanItemDto>({
  id: num,
  disk_freed: opt(num),
  bin_overflowed: bool,
  rule_id: str,
  path: str,
  size_on_disk: num,
  action: en(CLEAN_ACTION),
  command_line: opt(str),
  result: str,
  untrusted_after: opt(str),
  contents_recycled: opt(num),
  contents_kept: opt(num),
  contents_failed: opt(num),
  contents_bytes: opt(num),
  reasons: opt(arr(obj<ReasonDto>({ code: str, params: any }))),
  detail: opt(str),
});

const previewItem = obj<PreviewItemDto>({
  id: num,
  candidate_id: num,
  rule_id: str,
  path: str,
  size_on_disk: num,
  action: en(PREVIEW_ACTION),
  permanent_allowed: bool,
  command: opt(
    obj<PreviewCommandDto>({
      command_line: str,
      manual_line: str,
      tool: str,
      exe: str,
      verification: en(VERIFICATION),
      reason: opt(str),
      reasons: opt(arr(obj<ReasonDto>({ code: str, params: record(str) }))),
      sha256: opt(str),
    }),
  ),
});

const SHAPES: Record<string, Req> = {
  scan_history: obj<ScanHistoryDto>({
    volumes: arr(
      obj<VolumeHistoryDto>({
        letter: str,
        scan_id: opt(num),
        points: arr(
          obj<HistoryPointDto>({
            taken_at_ms: num,
            capacity: num,
            used: num,
            categories: arr(num),
          }),
        ),
        growth: opt(
          obj<GrowthDto>({
            from_ms: num,
            to_ms: num,
            grew: arr(folderDelta),
            shrank: arr(folderDelta),
          }),
        ),
        unreadable: opt(bool),
      }),
    ),
  }),
  explorer_view: obj<ExplorerView>({
    version: num,
    root: { t: 'object', shape: nodeShape as Record<string, Field> },
    category_bytes: opt(obj<CategoryBytes>({ logical: arr(num), on_disk: arr(num) })),
  }),
  drive: obj<DriveDto>({
    letter: str,
    root: str,
    class: en(['fixed', 'removable', 'network']),
    recycle_bin: bool,
    scannable: bool,
    cloud: opt(en(['google_drive'] as const satisfies readonly CloudDrive[])),
    total_bytes: num,
    free_bytes: num,
    label: opt(str),
    filesystem: opt(str),
    media: opt(
      en([
        'nvme',
        'ssd',
        'hdd',
        'removable',
        'network',
        'unknown',
      ] as const satisfies readonly DriveMedia[]),
    ),
  }),
  scan_started: obj<ScanStarted>({ scan_id: num }),
  recommendations_page: obj<RecommendationsPage>({
    scan_id: num,
    total: num,
    offset: num,
    total_freeable_bytes: num,
    items: arr(candidate),
    protected_zones: opt(
      arr(
        obj<ProtectedZoneDto>({
          node_id: num,
          name: str,
          path: str,
          name_es: opt(str),
          name_en: opt(str),
          on_disk: num,
          logical: num,
          is_dir: bool,
        }),
      ),
    ),
    disabled: arr(obj<DisabledRuleDto>({ id: str, reason: str, marker: opt(str) })),
    rules_note: opt(str),
    estimated_from_ms: opt(num),
  }),
  saved_scan: obj<SavedScanDto>({
    letter: str,
    finished_at_ms: num,
    elapsed_ms: num,
    entries: num,
    files: num,
    logical_bytes: num,
    allocated_bytes: num,
    category_bytes: obj<CategoryBytes>({ logical: arr(num), on_disk: arr(num) }),
    total_bytes: num,
    free_bytes: num,
    file_bytes: num,
    cleaned_bytes: num,
    cleaned_items: num,
  }),
  loaded_scan: obj<LoadedScanDto>({
    scan_id: num,
    read_only: bool,
    finished_at_ms: num,
    elevated: bool,
  }),
  cleaned_since: obj<CleanedSinceDto>({
    scan_id: num,
    ids: arr(num),
    bytes: num,
    freed_by_category: arr(num),
  }),
  about: obj<AboutDto>({
    version: str,
    install: en(['installed', 'portable']),
    windows_build: num,
    arch: str,
  }),
  appearance: obj<AppearanceDto>({
    accent: nullable(str),
    material: en(MATERIAL),
    blocked: nullable(en(BLOCKED)),
  }),
  crash_reports: obj<CrashReportsDto>({
    available: bool,
    permission: en(CRASH_REPORTS),
    saved: bool,
    reports: arr(obj<CrashReportDto>({ id: str, kind: en(CRASH_KIND), payload: str })),
  }),
  saved_scans_size: obj<SavedScansSizeDto>({ files: num, bytes: num }),
  settings_dto: obj<SettingsDto>({
    settings,
    read_only: bool,
    rejected: nullable(str),
    portable: bool,
    keeps_scheduled: bool,
    scheduling: bool,
  }),
  delete_local_data: obj<DeleteLocalDataDto>({
    removed_files: num,
    removed_dirs: num,
    failed_count: num,
    failed: arr(str),
    tasks_removed: num,
    tasks_failed_count: num,
    tasks_failed: arr(str),
  }),
  preview: obj<PreviewDto>({
    plan_id: str,
    items: arr(previewItem),
    total_bytes: num,
    skipped: opt(
      arr(
        obj<PreviewSkippedDto>({
          candidate_id: num,
          rule_id: str,
          reason: en(['tool_not_found'] as const),
          tool: str,
        }),
      ),
    ),
    contained: opt(arr(obj<PreviewContainedDto>({ candidate_id: num, inside: num }))),
  }),
  clean_report: obj<CleanReportDto>({
    plan_id: str,
    dry_run: bool,
    items: arr(cleanItem),
    cancelled: bool,
    lock_was_abandoned: bool,
    log_errors: num,
    freed_bytes: num,
    moved_to_recycle_bin_bytes: num,
    gain,
  }),
  update_progress_event: obj<UpdateProgressEvent>({
    phase: en(UPDATE_PHASE),
    received: num,
    total: nullable(num),
  }),
  cleanup_output_event: obj<CleanupOutputEvent>({
    plan_id: str,
    id: num,
    lines: arr(str),
    freed: opt(num),
  }),
  cleanup_progress_event: obj<CleanupProgressEvent>({
    plan_id: str,
    done: num,
    total: num,
    id: num,
    rule_id: str,
    finished: opt(cleanItem),
  }),
  plan_files_page: obj<PlanFilesPage>({
    scanned_at_ms: num,
    total: num,
    bytes: num,
    unreadable: num,
    matched: num,
    matched_bytes: num,
    offset: num,
    items: arr(
      obj<PlanFileDto>({
        folder: str,
        name: str,
        dir: bool,
        bytes: num,
        why: opt(
          en(['protected', 'excluded', 'cloud', 'unreadable', 'shared', 'same_file'] as const),
        ),
      }),
    ),
  }),
  approved_tool: obj<ApprovedToolDto>({ id: str, path: opt(str), approved_at_ms: opt(num) }),
  recycle_bin: nullable(obj<RecycleBinDto>({ bytes: num, items: num, capacity: opt(num) })),
  emptied_bin: obj<EmptiedBinDto>({ bytes: num, items: num, gain }),
  manual_report: obj<ManualReportDto>({
    items: arr(
      obj<ManualItemDto>({
        node_id: num,
        path: str,
        size_on_disk: num,
        result: str,
        contents_recycled: opt(num),
        contents_kept: opt(num),
        contents_failed: opt(num),
        kept_bytes: num,
        failed_bytes: num,
      }),
    ),
    cancelled: bool,
    lock_was_abandoned: bool,
    log_errors: num,
    moved_to_recycle_bin_bytes: num,
    kept_bytes: num,
  }),
  duplicates: obj<DuplicatesDto>({
    search_id: num,
    scan_id: num,
    min_size: num,
    groups: arr(
      obj<DuplicateGroupDto>({
        size: num,
        recoverable: num,
        copies: arr(
          obj<DuplicateCopyDto>({
            node_id: num,
            path: str,
            on_disk: num,
            modified_ms: num,
            tier: opt(en(TIER)),
          }),
        ),
      }),
    ),
    groups_dropped: num,
    recoverable: num,
    skipped: obj<DuplicatesSkippedDto>({
      cloud: num,
      system: num,
      hardlinks: num,
      reparse: num,
      excluded: num,
      unreadable: num,
    }),
    cancelled: bool,
  }),
  duplicates_progress_event: obj<DuplicatesProgressEvent>({
    scan_id: num,
    phase: en(['sizes', 'partial', 'full']),
    files_done: num,
    files_total: num,
    bytes_done: num,
    bytes_total: num,
  }),
  oplog_page: obj<OplogPage>({
    total: num,
    offset: num,
    next: opt(num),
    runs: arr(obj<OplogRun>({ id: str, day: bool, records: arr(any), omitted: opt(num) })),
    rules: arr(obj<RuleNameDto>({ rule_id: str, name_es: str, name_en: str })),
  }),
  export: obj<ExportDto>({ exported: bool, lines: num }),
  progress_event: obj<ProgressEvent>({
    scan_id: num,
    entries: num,
    directories: num,
    logical_bytes: num,
    allocated_bytes: num,
    access_denied: num,
    categories: arr(num),
    elapsed_ms: num,
    top: arr(obj<TopDto>({ name: str, allocated_bytes: num, category: en(CATEGORY) })),
    done: bool,
    cancelled: bool,
    current_path: opt(str),
    finalizing: opt(obj<FinalizingDto>({ step: en(FINAL_STEP), done: num, total: num })),
  }),
  finished_event: obj<FinishedEvent>({
    scan_id: num,
    outcome: en(OUTCOME),
    message: opt(str),
    entries: num,
    files: num,
    elapsed_ms: num,
    finished_at_ms: num,
    elevated: bool,
    reason: opt(en(['drive_gone'])),
  }),
  saved_event: obj<SavedEvent>({ scan_id: num, save_error: opt(en(['disk_full', 'failed'])) }),
  recommendations_changed_event: obj<RecommendationsChangedEvent>({
    scan_id: num,
    ids: arr(nullable(num)),
  }),
  ipc_error: obj<IpcErrorPayload>({ code: en(ERROR_CODES), message: str }),
  scheduled: obj<ScheduledDto>({
    id: str,
    mode: en(MODE),
    target: str,
    rules: arr(str),
    brake,
    preview_bytes: record(num),
    approval: nullable(obj<ApprovalDto>({ items: num, bytes: num })),
    schedule: nullable(schedule),
    next_run: nullable(str),
  }),
  scheduled_without_schedule: obj<ScheduledDto>({
    id: str,
    mode: en(MODE),
    target: str,
    rules: arr(str),
    brake,
    preview_bytes: record(num),
    approval: nullable(obj<ApprovalDto>({ items: num, bytes: num })),
    schedule: nullable(schedule),
    next_run: nullable(str),
  }),
  scheduled_input: obj<ScheduledInput>({
    drive: str,
    mode: opt(en(MODE)),
    rules: opt(arr(str)),
    brake: opt(brake),
    preview_bytes: opt(record(num)),
    plan_id: opt(str),
    schedule,
  }),
  task_result: obj<TaskResultDto>({
    task_id: str,
    started_utc: str,
    mode: en(MODE),
    outcome: en(TASK_OUTCOME),
    reason: nullable(str),
    found_bytes: num,
    moved_to_recycle_bin_bytes: num,
    items_total: num,
    items_done: num,
    items_skipped: num,
    rules: arr(obj<{ rule_id: string; bytes: number }>({ rule_id: str, bytes: num })),
    braked: arr(
      obj<TaskResultDto['braked'][number]>({
        rule_id: str,
        planned_bytes: num,
        reference_bytes: num,
      }),
    ),
    warnings: arr(str),
    log_ref: nullable(str),
    lock_was_abandoned: bool,
    seen: bool,
  }),
  update_info: obj<UpdateInfoDto>({
    status: en(UPDATE),
    version: nullable(str),
    notes: nullable(str),
    portable: bool,
    releases_url: nullable(str),
    portable_package: bool,
    message: nullable(str),
  }),
  cloud_storage: obj<CloudStorageDto>({
    roots: arr(
      obj<SyncRootDto>({
        id: num,
        provider: en([
          'onedrive',
          'google_drive',
          'dropbox',
          'icloud',
          'box',
          'other',
        ] as const satisfies readonly CloudProvider[]),
        name: str,
        path: str,
        measured: bool,
        local_bytes: num,
        online_only_bytes: num,
        pinned_bytes: num,
        files: num,
        online_only_files: num,
        can_free_up: bool,
      }),
    ),
    drivefs: opt(
      obj<DriveFsDto>({ drive: str, content_cache_bytes: num, total_bytes: num, accounts: num }),
    ),
  }),
  free_up: obj<FreeUpDto>({
    scan_id: num,
    groups: arr(obj<FreeUpGroupDto>({ id: num, root: str, folder: str, bytes: num, files: num })),
    total_bytes: num,
    total_files: num,
    truncated: bool,
  }),
  free_up_report: obj<FreeUpReportDto>({
    requested: num,
    requested_bytes: num,
    freed_bytes: num,
    pending: num,
    skipped: num,
    failed: num,
  }),
  stale_tasks: obj<StaleTasksDto>({ count: num }),
};

// ---- validator ----------------------------------------------------------------------------

/** Problems of `value` against `field`, as `path: reason` lines. Empty means it matches. */
function check(field: Field, value: unknown, path: string, shapeOfNode?: boolean): string[] {
  if (value === null) {
    return field.nullable ? [] : [`${path}: null, but the type is not nullable`];
  }
  switch (field.t) {
    case 'any':
      return [];
    case 'number':
    case 'string':
    case 'boolean':
      return typeof value === field.t ? [] : [`${path}: expected ${field.t}`];
    case 'enum':
      return typeof value === 'string' && field.values.includes(value)
        ? []
        : [`${path}: ${JSON.stringify(value)} is not one of ${field.values.join('|')}`];
    case 'array': {
      if (!Array.isArray(value)) return [`${path}: expected an array`];
      // `children` is typed `any` in the schema (it is recursive): it is the node shape.
      const of: Field = shapeOfNode
        ? { t: 'object', shape: nodeShape as Record<string, Field> }
        : field.of;
      return value.flatMap((v, i) => check(of, v, `${path}[${i}]`));
    }
    case 'record':
      return typeof value === 'object' && !Array.isArray(value)
        ? Object.entries(value).flatMap(([k, v]) => check(field.of, v, `${path}.${k}`))
        : [`${path}: expected an object`];
    case 'object':
      return checkKeys(field.shape, value, path);
    case 'union': {
      if (typeof value !== 'object' || Array.isArray(value)) return [`${path}: expected an object`];
      const tag = (value as Record<string, unknown>)[field.tag];
      const variant = typeof tag === 'string' ? field.variants[tag] : undefined;
      if (!variant) return [`${path}.${field.tag}: unknown variant ${JSON.stringify(tag)}`];
      return checkKeys({ [field.tag]: str, ...variant }, value, path);
    }
  }
}

function checkKeys(shape: Record<string, Field>, value: unknown, path: string): string[] {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return [`${path}: expected an object`];
  }
  const record = value as Record<string, unknown>;
  const problems: string[] = [];
  for (const key of Object.keys(record)) {
    if (!(key in shape)) problems.push(`${path}.${key}: sent by Rust, missing in types.ts`);
  }
  for (const [key, field] of Object.entries(shape)) {
    if (!(key in record)) {
      if (!field.optional) problems.push(`${path}.${key}: required in types.ts, not sent by Rust`);
      continue;
    }
    problems.push(...check(field, record[key], `${path}.${key}`, key === 'children'));
  }
  return problems;
}

/** Optional keys that the fixture does not carry: `full` must exercise all of them. */
function missingOptional(field: Field, value: unknown, path: string): string[] {
  if (value === null || typeof value !== 'object') return [];
  if (Array.isArray(value)) {
    const of =
      field.t === 'array'
        ? field.of
        : ({ t: 'object', shape: nodeShape as Record<string, Field> } as Field);
    return value.flatMap((v, i) => missingOptional(of, v, `${path}[${i}]`));
  }
  const record = value as Record<string, unknown>;
  if (field.t === 'object') {
    return Object.entries(field.shape).flatMap(([key, f]) => {
      if (!(key in record)) return f.optional ? [`${path}.${key}`] : [];
      const next = key === 'children' ? ({ t: 'array', of: f } as Field) : f;
      return missingOptional(next, record[key], `${path}.${key}`);
    });
  }
  return [];
}

// ---- tests --------------------------------------------------------------------------------

type Fixture = { full: unknown; minimal?: unknown };
const modules = import.meta.glob<Fixture>('./__contract__/*.json', {
  eager: true,
  import: 'default',
});
const fixtures = new Map(
  Object.entries(modules).map(([file, body]) => [file.replace(/^.*\/(.*)\.json$/, '$1'), body]),
);

describe('IPC contract: Rust fixtures against types.ts', () => {
  it('has a schema for every fixture and a fixture for every schema', () => {
    const names = [...fixtures.keys()].filter((n) => n !== 'enums').sort();
    expect(names).toEqual(Object.keys(SHAPES).sort());
  });

  for (const [name, shape] of Object.entries(SHAPES)) {
    describe(name, () => {
      const fixture = fixtures.get(name);
      it('the full example has exactly the keys of the type', () => {
        expect(fixture, `${name}.json is missing: run the cargo contract test`).toBeDefined();
        expect(check(shape, fixture?.full, name)).toEqual([]);
      });
      it('the full example carries every optional key', () => {
        // Only sample types that can hold optional fields (a union has per-variant fields).
        expect(missingOptional(shape, fixture?.full, name)).toEqual([]);
      });
      it('the minimal example (optional fields empty) still matches', () => {
        if (fixture?.minimal === undefined) return;
        expect(check(shape, fixture.minimal, name)).toEqual([]);
      });
    });
  }

  it('the enum lists of Rust and of types.ts are the same', () => {
    const rust = fixtures.get('enums')?.full as Record<string, string[]>;
    expect(rust).toBeDefined();
    const ts: Record<string, readonly string[]> = {
      error_code: ERROR_CODES,
      accent: ACCENT,
      appearance_blocked: BLOCKED,
      crash_kind: CRASH_KIND,
      crash_reports: CRASH_REPORTS,
      material: MATERIAL,
      category: CATEGORY,
      risk: RISK,
      method: METHOD,
      scan_outcome: OUTCOME,
      final_step: FINAL_STEP,
      update_status: UPDATE,
      weekday: WEEKDAY,
      task_mode: MODE,
      task_outcome: TASK_OUTCOME,
      update_phase: UPDATE_PHASE,
      item_result: ITEM_RESULT,
      item_result_in_recycle_bin: ITEM_RESULT.filter(isInRecycleBin),
    };
    expect(Object.keys(rust).sort()).toEqual(Object.keys(ts).sort());
    for (const [key, values] of Object.entries(ts)) {
      expect([...(rust[key] ?? [])].sort(), key).toEqual([...values].sort());
    }
  });

  it('the UI reads every result token the engine writes', () => {
    // Rust lists every `ItemResult` token and which ones its report counts as sent to the Recycle
    // Bin (`item_result_in_recycle_bin`); the UI must say «sent» for exactly those.
    const rust = fixtures.get('enums')?.full as Record<string, string[]>;
    const tokens = rust['item_result'] ?? [];
    expect(tokens.length).toBeGreaterThan(0);
    expect(tokens.filter(isInRecycleBin).sort()).toEqual(
      [...(rust['item_result_in_recycle_bin'] ?? [])].sort(),
    );
    // With a reason after `:` it is still the same result.
    expect(isInRecycleBin('moved_to_recycle_bin')).toBe(true);
    expect(resultKind('skipped:in_use')).toBe('skipped');
    // `recycled` is not a token of the engine: nothing counts it as sent.
    expect(isInRecycleBin('recycled')).toBe(false);
  });

  it('detects a field dropped or added on one side', () => {
    const drive = SHAPES['drive'] as Req;
    const good = fixtures.get('drive')?.full as Record<string, unknown>;
    const { free_bytes: _dropped, ...without } = good;
    void _dropped;
    expect(check(drive, without, 'drive')).toEqual([
      'drive.free_bytes: required in types.ts, not sent by Rust',
    ]);
    expect(check(drive, { ...good, extra: 1 }, 'drive')).toEqual([
      'drive.extra: sent by Rust, missing in types.ts',
    ]);
  });
});

// Type-level checks, nothing at runtime: the schema above must cover `ErrorCode` fully.
const _errorCodes: Record<ErrorCode, true> = {
  InvalidArgument: true,
  NotFound: true,
  NoScan: true,
  Busy: true,
  Rejected: true,
  Cancelled: true,
  ReadOnly: true,
  Failed: true,
  UnsupportedInPortable: true,
  Internal: true,
};
void _errorCodes;
