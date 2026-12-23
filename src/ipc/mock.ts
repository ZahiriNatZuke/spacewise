// Simulated IPC client: same interface as the real one, deterministic data, and a few controls
// so tests and the Playwright run can force Busy, Cancelled, Rejected and progress. Profile
// paths in the data use only the user name `usuario`.

import rules from '../../docs/rules/disk-rules-seed.json';
import type { CommandName } from './client';
import {
  IpcError,
  type Category,
  type CandidateDto,
  type CleanItemDto,
  type CleanReportDto,
  type CloudStorageDto,
  type ElevatedReportDto,
  type ErrorCode,
  type ExplorerView,
  type DriveDto,
  type DuplicatesDto,
  type ApprovedToolDto,
  type PlanFileDto,
  type CleanupOutputEvent,
  type CleanupProgressEvent,
  type DuplicatesProgressEvent,
  type RecycleBinDto,
  type FinishedEvent,
  type FreeUpDto,
  type FreeUpReportDto,
  type ManualReportDto,
  type IpcApi,
  type NodeView,
  type OplogRecord,
  type OplogRun,
  type PreviewContainedDto,
  type PreviewDto,
  type PreviewItemDto,
  type PreviewSkippedDto,
  type ProgressEvent,
  type ProtectedZoneDto,
  type RecommendationsChangedEvent,
  type SavedEvent,
  type SavedScanDto,
  type ScanHistoryDto,
  type ScanOutcome,
  type ScheduleDto,
  type Weekday,
  type ScheduledDto,
  type ScheduledInput,
  type Settings,
  type SettingsDto,
  type AppearanceDto,
  type CrashReportDto,
  type CrashReportsDto,
  type UpdateProgressEvent,
  type UpdateInfoDto,
  type TaskResultDto,
} from './types';

const MIB = 1024 * 1024;
const GIB = 1024 * MIB;
const MAX_CHILDREN = 40;
const DEFAULT_DEPTH = 3;
const MIN_DEPTH = 3;
const MAX_DEPTH = 8;
const MAX_PAGE_LIMIT = 500;
const OPLOG_TOTAL = 25;

export type DialogAnswer = 'accept' | 'cancel';

export interface MockCall {
  command: CommandName;
  args: Record<string, unknown>;
}

export interface MockControls {
  /** The next call of `command` fails with this code (once). */
  failNext(command: CommandName, code: ErrorCode, message?: string): void;
  /** Every call of `command` fails until `clearFailures`. */
  failAlways(command: CommandName, code: ErrorCode, message?: string): void;
  clearFailures(): void;
  /** While true, the commands that can answer `Busy` do, and `getCleanupBusy` says true. */
  setBusy(busy: boolean): void;
  /** What the native confirmation dialogs answer; `cancel` gives `Cancelled`. */
  setDialogAnswer(answer: DialogAnswer): void;
  /** The folder the next `pickMarkerFolder` returns (`null`: the user cancels). */
  setPickedFolder(folder: string | null): void;
  /** Whether `elevationAvailable` answers true. */
  setElevationAvailable(available: boolean): void;
  /** Emits `scan://progress` for the current scan. */
  emitProgress(partial?: Partial<ProgressEvent>): void;
  /** Emits `scan://finished` and, when completed, makes the scan readable. */
  finishScan(outcome?: ScanOutcome, message?: string, reason?: FinishedEvent['reason']): void;
  /** While true, the scheduling commands answer `UnsupportedInPortable` (REQ-079). */
  setPortable(portable: boolean): void;
  /** What Windows reports about its accent and its materials. */
  setAppearance(next: Partial<Pick<AppearanceDto, 'accent' | 'blocked'>>): void;
  /** Whether this build can send crash reports. */
  setCrashAvailable(available: boolean): void;
  /** Si la elección del permiso de informes se pudo escribir. */
  setCrashSaved(saved: boolean): void;
  /** A fatal error left a report. */
  crash(kind: CrashReportDto['kind']): void;
  /** A portable copy that can schedule: own data folder on a fixed drive (REQ-100). */
  setPortableScheduling(on: boolean): void;
  /** The release carries a signed portable zip the portable copy can stage (REQ-101). */
  setPortablePackage(on: boolean): void;
  /** Tasks that point at a moved portable CLI, reported only in the portable build (REQ-100). */
  setStaleTasks(count: number): void;
  /** Drives `listDrives` returns instead of the default ones (`null`: the defaults). */
  setDrives(drives: DriveDto[] | null): void;
  /** What `getCloudStorage` returns (default: no sync roots, no Google Drive). */
  setCloudStorage(storage: CloudStorageDto): void;
  /** The folders `getFreeUp` lists for the readable scan (default: none). */
  setFreeUp(groups: FreeUpDto['groups']): void;
  /** Sets what `getScheduledResult` returns for a task (`null` clears it). */
  setScheduledResult(taskId: string, result: Omit<TaskResultDto, 'seen'> | null): void;
  /** The version `checkForUpdate` finds on the simulated release (`null`: up to date). */
  setAvailableUpdate(version: string | null): void;
  /**
   * Puts (or, with `null`, removes) a saved scan of `letter` on the simulated disk, as if a scan
   * of that drive had finished at `finishedAtMs` in an earlier session (REQ-082).
   */
  setSavedScan(letter: string, finishedAtMs: number | null): void;
  /** The next completed scan cannot be saved: its saved event carries this `save_error`. */
  failNextSave(error: 'disk_full' | 'failed'): void;
  /** Every command call so far, in order. */
  calls(): readonly MockCall[];
  /** Whether expert mode is on in the simulated backend. */
  expertMode(): boolean;
}

export interface MockOptions {
  /** Finish the scan right after `startScan` (default true). */
  autoFinishScan?: boolean;
  /** Add a candidate that admits permanent delete, to see its option and dialog (default false). */
  permanentDeleteCandidate?: boolean;
  /** Drives that start with a saved scan from an earlier session (default none). */
  savedScans?: readonly string[];
  /** Add two `elevated` candidates (the same rule twice plus another), default false. */
  elevatedCandidates?: boolean;
  /** A new install: the welcome has not been seen yet (default false). */
  firstRun?: boolean;
  /** The administrator helper exists (default true). */
  elevationAvailable?: boolean;
  /** The folder of the app is open to other accounts: nothing is elevated from there (default false). */
  elevationBlocked?: boolean;
  /** Command rules whose tool is not on the computer: rule id → tool name (default none). */
  missingTools?: Readonly<Record<string, string>>;
  /** Tools the user allowed (default none). */
  approvedTools?: readonly ApprovedToolDto[];
  /** Presentable names and real rule ids, for the tour of the app (default false). */
  example?: boolean;
  /** Recycle Bin per drive letter; a drive without one is missing (default: some on `C`). */
  recycleBins?: Readonly<Record<string, RecycleBinDto>>;
}

export interface MockIpc {
  api: IpcApi;
  controls: MockControls;
}

// ---- Deterministic data ----------------------------------------------------------------------

interface TreeNode {
  id: number;
  name: string;
  kind: 'dir' | 'file';
  category: Category;
  size: number;
  children: TreeNode[];
  /** Protected zone (REQ-018): `Windows` and everything under it. */
  protected: boolean;
  /** Full path, `C:\Users\usuario`, to match the exclusions. */
  path: string;
}

/** `scale` makes the categories weigh differently, so the bar and the manifest look like a disk. */
const TOP_LEVEL: readonly { name: string; category: Category; scale: number }[] = [
  { name: 'Users', category: 'personal', scale: 1 },
  { name: 'Windows', category: 'system', scale: 0.55 },
  { name: 'Program Files', category: 'apps', scale: 0.45 },
  { name: 'Juegos', category: 'games', scale: 1.8 },
  { name: 'ProgramData', category: 'other', scale: 0.2 },
];

// Names of the example of the tour. As they are on the disk of a Windows in any language.
const EXAMPLE_USER = 'alex';
const EXAMPLE_NAMES: Readonly<Record<string, readonly string[]>> = {
  Users: [EXAMPLE_USER, 'Public'],
  [EXAMPLE_USER]: ['Videos', 'Pictures', 'AppData', 'Downloads', 'Documents', 'Music', 'Desktop'],
  Windows: ['WinSxS', 'System32', 'SoftwareDistribution', 'Installer', 'Fonts', 'Temp'],
  'Program Files': ['Office', 'Studio', 'Photos', 'Browser', 'Music', 'Tools'],
  Games: ['Galaxy', 'Racing', 'Islands', 'Chess', 'Puzzle'],
  ProgramData: ['Packages', 'Cache', 'Logs'],
};

/**
 * Four levels: root, 5 folders, 40 children each, then 40 children under the first 3 of those and
 * 40 files under the first of those. Sizes fall with the index so «largest first» holds.
 */
function buildTree(example: boolean): { byId: Map<number, TreeNode> } {
  const byId = new Map<number, TreeNode>();
  let next = 0;
  const make = (name: string, kind: 'dir' | 'file', category: Category, size: number): TreeNode => {
    const node: TreeNode = {
      id: next++,
      name,
      kind,
      category,
      size,
      children: [],
      protected: false,
      path: name,
    };
    byId.set(node.id, node);
    return node;
  };
  const fill = (parent: TreeNode, level: number, seed: number, scale: number): void => {
    const withChildren = level === 2 ? 3 : level === 3 ? 1 : 0;
    const names = example ? (EXAMPLE_NAMES[parent.name] ?? ['2024', '2025', '2026']) : null;
    const total = level === 4 ? MAX_CHILDREN : (names?.length ?? MAX_CHILDREN);
    for (let i = 0; i < total; i += 1) {
      const isFile = level === 4;
      const size = Math.max(1, Math.floor((scale * 40 * GIB) / (level * level) / (i + 1)) + seed);
      const name =
        names !== null && !isFile
          ? (names[i] ?? '')
          : names !== null
            ? `file-${pad2(i + 1)}.dat`
            : level === 2 && parent.name === 'Users' && i === 0
              ? 'usuario'
              : `${isFile ? 'archivo' : 'carpeta'}-${String(i).padStart(2, '0')}`;
      const child = make(name, isFile ? 'file' : 'dir', parent.category, size);
      child.protected = parent.protected;
      child.path = `${parent.path}\\${name}`;
      parent.children.push(child);
      if (i < withChildren) fill(child, level + 1, seed, scale);
    }
    parent.size = parent.children.reduce((sum, c) => sum + c.size, 0);
  };
  const root = make('C:\\', 'dir', 'other', 0);
  root.path = 'C:';
  TOP_LEVEL.forEach((top, index) => {
    const name = example && top.name === 'Juegos' ? 'Games' : top.name;
    const node = make(name, 'dir', top.category, 0);
    node.path = `C:\\${name}`;
    node.protected = top.name === 'Windows';
    root.children.push(node);
    fill(node, 2, index, top.scale);
  });
  root.size = root.children.reduce((sum, c) => sum + c.size, 0);
  return { byId };
}

/**
 * Simplified matcher of the mock: a pattern (no wildcards but a final `\\**`) covers the path
 * and everything under it, ignoring case. The real one is `ExclusionSet` in crates/rules.
 */
export function mockIsExcluded(path: string, exclusions: readonly string[]): boolean {
  const target = path.toLowerCase();
  return exclusions.some((raw) => {
    const pattern = raw
      .replace(/\//g, '\\')
      .replace(/\\\*\*$/, '')
      .replace(/\\+$/, '')
      .toLowerCase();
    return pattern !== '' && (target === pattern || target.startsWith(`${pattern}\\`));
  });
}

function toView(
  node: TreeNode,
  depth: number,
  isExcluded: (path: string) => boolean = () => false,
): NodeView {
  const view: NodeView = {
    id: node.id,
    name: node.name,
    kind: node.kind,
    category: node.category,
    logical: node.size,
    on_disk: Math.ceil(node.size / 4096) * 4096,
    protected: node.protected,
  };
  if (isExcluded(node.path)) view.excluded = true;
  // Windows is the System tier (REQ-089); the drive root holds it.
  if (node.protected) view.tier = 'system';
  if (node.id === 0) view.contains_system = true;
  const held = new Map<Category, number>();
  const count = (at: typeof node) => {
    if (at.children.length > 0) at.children.forEach(count);
    else held.set(at.category, (held.get(at.category) ?? 0) + at.size);
  };
  count(node);
  if (held.size > 1) view.inside = [...held].sort((a, b) => b[1] - a[1]).map(([id]) => id);
  if (node.children.length > 0) {
    if (depth > 0) {
      view.children = node.children
        .slice(0, MAX_CHILDREN)
        .sort((a, b) => b.size - a.size || a.id - b.id)
        .map((child) => toView(child, depth - 1, isExcluded));
    } else {
      view.more = true;
    }
  }
  return view;
}

const DRIVES: readonly DriveDto[] = [
  {
    letter: 'C',
    root: 'C:\\',
    class: 'fixed',
    total_bytes: 476 * GIB,
    free_bytes: 120 * GIB,
    label: 'Windows',
    filesystem: 'NTFS',
    media: 'nvme',
    recycle_bin: false,
    scannable: true,
  },
  {
    letter: 'D',
    root: 'D:\\',
    class: 'fixed',
    total_bytes: 931 * GIB,
    free_bytes: 500 * GIB,
    label: 'Datos',
    filesystem: 'NTFS',
    media: 'hdd',
    recycle_bin: false,
    scannable: true,
  },
  {
    letter: 'E',
    root: 'E:\\',
    class: 'removable',
    total_bytes: 64 * GIB,
    free_bytes: 30 * GIB,
    filesystem: 'exFAT',
    media: 'removable',
    recycle_bin: false,
    scannable: true,
  },
];

const USER_DIR = 'C:\\Users\\usuario';

const DAY_MS = 24 * 60 * 60 * 1000;
/** Last simulated scan: 1 Dec 2026, 10:00 UTC. */
const LAST_SCAN_MS = Date.UTC(2026, 11, 1, 10, 0, 0);

/** Scan history of the mock: eight weekly scans of C: and three of D: (REQ-086). */
export function mockHistory(example = false): ScanHistoryDto {
  // Folders of the simulated tree, so the ones that are still there open on the map.
  const [games, user] = example
    ? ['Games\\Galaxy', EXAMPLE_USER]
    : ['Juegos\\carpeta-00', 'usuario'];
  const [first, second, third] = example
    ? ['Downloads', 'AppData', 'Videos']
    : ['carpeta-00', 'carpeta-01', 'carpeta-02'];
  const points = (capacity: number, used: readonly number[], every: number) =>
    used.map((gib, i) => ({
      taken_at_ms: LAST_SCAN_MS - (used.length - 1 - i) * every * DAY_MS,
      capacity,
      used: gib * GIB,
      categories: [90, 40, 45, 25, 30, 15, 60, 10].map((share) =>
        Math.round((share / 315) * gib * GIB),
      ),
    }));
  return {
    volumes: [
      {
        letter: 'C',
        points: points(476 * GIB, [318, 322, 321, 329, 334, 331, 347, 356], 7),
        growth: {
          from_ms: LAST_SCAN_MS - 7 * DAY_MS,
          to_ms: LAST_SCAN_MS,
          grew: [
            { path: games, before: 61 * GIB, after: 72 * GIB },
            { path: `Users\\${user}\\${first}`, before: 8 * GIB, after: 12 * GIB },
            { path: `Users\\${user}\\${second}`, before: 21 * GIB, after: 23 * GIB },
          ],
          shrank: [
            { path: `Users\\${user}\\${third}`, before: 15 * GIB, after: 11 * GIB },
            { path: 'ProgramData\\Old', before: 2 * GIB, after: 0 },
          ],
        },
      },
      {
        letter: 'D',
        points: points(931 * GIB, [402, 415, 431], 14),
        growth: {
          from_ms: LAST_SCAN_MS - 14 * DAY_MS,
          to_ms: LAST_SCAN_MS,
          grew: [{ path: 'Fotos\\2026', before: 40 * GIB, after: 56 * GIB }],
          shrank: [],
        },
      },
    ],
  };
}

function candidate(
  id: number,
  fields: Partial<CandidateDto> &
    Pick<CandidateDto, 'rule_id' | 'path' | 'risk' | 'method' | 'freeable_bytes'>,
): CandidateDto {
  return {
    id,
    node_id: id + 1,
    regenerates: false,
    has_settings_action: false,
    actionability: { kind: 'executable' },
    preselected: false,
    permanent_delete_allowed: false,
    logical_bytes: fields.freeable_bytes,
    files: 100 + id,
    shared_files: 0,
    cloud_files: 0,
    unreadable_files: 0,
    from_tree_only: false,
    protected: false,
    ...fields,
  };
}

const BASE_CANDIDATES: readonly CandidateDto[] = [
  candidate(0, {
    rule_id: 'temp-usuario',
    category: 'cache',
    desc_es: 'Archivos temporales de tus programas',
    desc_en: 'Temporary files of your programs',
    name_es: 'Archivos temporales del usuario',
    name_en: 'User temporary files',
    loss_es: 'Se pierden archivos temporales sin usar; los programas los vuelven a crear.',
    loss_en: 'Unused temporary files are lost; programs recreate them.',
    path: `${USER_DIR}\\AppData\\Local\\Temp`,
    risk: 'seguro',
    method: 'recycle',
    freeable_bytes: 3 * GIB,
    regenerates: true,
    preselected: true,
  }),
  candidate(1, {
    rule_id: 'cache-npm',
    category: 'dev',
    desc_es: 'Paquetes de Node descargados por npm',
    desc_en: 'Node packages downloaded by npm',
    name_es: 'Caché de npm',
    name_en: 'npm cache',
    loss_es: 'Hay que volver a descargar los paquetes de npm la próxima vez que se usen.',
    loss_en: 'npm packages have to be downloaded again the next time they are used.',
    path: `${USER_DIR}\\AppData\\Local\\npm-cache`,
    risk: 'seguro',
    method: 'command',
    freeable_bytes: 2 * GIB,
    regenerates: true,
    preselected: true,
  }),
  candidate(2, {
    rule_id: 'windows-update',
    category: 'system',
    desc_es: 'Actualizaciones de Windows ya descargadas',
    desc_en: 'Windows updates already downloaded',
    name_es: 'Caché de Windows Update',
    name_en: 'Windows Update cache',
    loss_es: 'Windows vuelve a descargar las actualizaciones que necesite.',
    loss_en: 'Windows downloads the updates it needs again.',
    path: 'C:\\Windows\\SoftwareDistribution\\Download',
    risk: 'revisar',
    method: 'command',
    freeable_bytes: 1536 * MIB,
  }),
  candidate(3, {
    rule_id: 'descargas-antiguas',
    category: 'personal',
    desc_es: 'Instaladores que descargaste hace tiempo',
    desc_en: 'Installers you downloaded a while ago',
    name_es: 'Descargas antiguas',
    name_en: 'Old downloads',
    loss_es:
      'Los instaladores viejos van a la Papelera; si hacen falta, hay que volver a descargarlos.',
    loss_en: 'Old installers go to the Recycle Bin; if needed, they have to be downloaded again.',
    path: `${USER_DIR}\\Downloads`,
    risk: 'revisar',
    method: 'recycle',
    freeable_bytes: 900 * MIB,
    permanent_delete_allowed: true,
  }),
  candidate(4, {
    rule_id: 'hibernacion',
    category: 'system',
    desc_es: 'Copia de la memoria para hibernar el equipo',
    desc_en: 'Memory copy used to hibernate the computer',
    name_es: 'Archivo de hibernación',
    name_en: 'Hibernation file',
    loss_es: 'Spacewise no borra nada aquí: solo muestra la acción oficial.',
    loss_en: 'Spacewise deletes nothing here: it only shows the official action.',
    has_settings_action: true,
    official_action: 'powercfg /h off',
    path: 'C:\\hiberfil.sys',
    risk: 'peligroso',
    method: 'command',
    freeable_bytes: 6 * GIB,
    actionability: { kind: 'informative', reason: 'dangerous' },
  }),
  candidate(5, {
    rule_id: 'docker-prune',
    category: 'dev',
    desc_es: 'Imágenes y contenedores de Docker Desktop',
    desc_en: 'Docker Desktop images and containers',
    name_es: 'Imágenes y contenedores de Docker',
    name_en: 'Docker images and containers',
    loss_es: 'Se pierden las imágenes y contenedores que Docker ya no usa.',
    loss_en: 'Images and containers that Docker no longer uses are lost.',
    guide_text: 'docker builder prune -f',
    steps_es: 'En Docker Desktop: Troubleshoot > Clean / Purge data.',
    steps_en: 'In Docker Desktop: Troubleshoot > Clean / Purge data.',
    path: `${USER_DIR}\\AppData\\Local\\Docker`,
    risk: 'revisar',
    method: 'command',
    freeable_bytes: 4 * GIB,
    actionability: { kind: 'guide' },
  }),
];

/**
 * Offered only with `permanentDeleteCandidate`: the tests count the base candidates.
 */
const PERMANENT_CANDIDATE: CandidateDto =
  // Safe, regenerates, goes to the bin and may be deleted for good (REQ-050): the only one that
  // offers «Para siempre» and the permanent-delete dialog.
  candidate(6, {
    rule_id: 'chrome-cache',
    category: 'cache',
    name_es: 'Caché de Chrome',
    name_en: 'Chrome cache',
    desc_es: 'Páginas y recursos que Chrome guardó para ir más rápido',
    desc_en: 'Pages and resources Chrome kept to load faster',
    loss_es: 'Las páginas tardan un poco más en abrir la primera vez.',
    loss_en: 'Pages take a little longer to open the first time.',
    path: `${USER_DIR}\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Cache`,
    risk: 'seguro',
    method: 'recycle',
    freeable_bytes: 2560 * MIB,
    regenerates: true,
    preselected: true,
    permanent_delete_allowed: true,
  });

/** Offered only with `elevatedCandidates`: two candidates of one rule plus one of another. */
const ELEVATED_CANDIDATES: readonly CandidateDto[] = [
  candidate(7, {
    rule_id: 'windows-update-cache',
    category: 'system',
    name_es: 'Descargas de Windows Update',
    name_en: 'Windows Update downloads',
    desc_es: 'Archivos que Windows descargó para actualizarse',
    desc_en: 'Files Windows downloaded to update itself',
    loss_es: 'Windows los vuelve a descargar si los necesita.',
    loss_en: 'Windows downloads them again if it needs them.',
    path: 'C:\\Windows\\SoftwareDistribution\\Download',
    risk: 'revisar',
    method: 'delete',
    freeable_bytes: 900 * MIB,
    actionability: { kind: 'elevated' },
  }),
  candidate(8, {
    rule_id: 'windows-update-cache',
    category: 'system',
    name_es: 'Descargas de Windows Update',
    name_en: 'Windows Update downloads',
    loss_es: 'Windows los vuelve a descargar si los necesita.',
    loss_en: 'Windows downloads them again if it needs them.',
    path: 'C:\\Windows\\SoftwareDistribution\\DeliveryOptimization',
    risk: 'revisar',
    method: 'delete',
    freeable_bytes: 300 * MIB,
    actionability: { kind: 'elevated' },
  }),
  candidate(9, {
    rule_id: 'windows-old',
    category: 'system',
    name_es: 'Instalación anterior de Windows',
    name_en: 'Previous Windows installation',
    loss_es: 'Ya no podrás volver a la versión anterior de Windows.',
    loss_en: 'You will no longer be able to go back to the previous Windows version.',
    path: 'C:\\Windows.old',
    risk: 'peligroso',
    method: 'delete',
    freeable_bytes: 12 * GIB,
    actionability: { kind: 'elevated' },
  }),
];

const EXAMPLE_DIR = ['C:', 'Users', EXAMPLE_USER].join('\\');

/** What the example offers to clean: rules of the real list, so their texts are the real ones. */
function exampleCandidates(): CandidateDto[] {
  const offer: readonly (Pick<CandidateDto, 'rule_id' | 'risk' | 'freeable_bytes'> & {
    folder: string;
  })[] = [
    { rule_id: 'user-temp', risk: 'seguro', freeable_bytes: 3 * GIB, folder: 'Temp' },
    {
      rule_id: 'chrome-cache',
      risk: 'seguro',
      freeable_bytes: 2560 * MIB,
      folder: 'Google\\Chrome\\User Data\\Default\\Cache',
    },
    { rule_id: 'thumbcache', risk: 'seguro', freeable_bytes: 400 * MIB, folder: 'Explorer' },
    { rule_id: 'huggingface-cache', risk: 'revisar', freeable_bytes: 6 * GIB, folder: 'models' },
  ];
  return offer.map(({ folder, ...fields }, id) => {
    const rule = rules.find((r) => r.id === fields.rule_id);
    return candidate(id, {
      ...fields,
      name_es: rule?.name_es,
      name_en: rule?.name_en,
      desc_es: rule?.desc_es,
      desc_en: rule?.desc_en,
      loss_es: rule?.loss_es,
      loss_en: rule?.loss_en,
      path: `${EXAMPLE_DIR}\\AppData\\Local\\${folder}`,
      method: 'recycle',
      regenerates: true,
      preselected: fields.risk === 'seguro',
    });
  });
}

const UNKNOWN_TOOL_ID = 2;

const WEEKDAY_INDEX: Record<Weekday, number> = {
  sunday: 0,
  monday: 1,
  tuesday: 2,
  wednesday: 3,
  thursday: 4,
  friday: 5,
  saturday: 6,
};

const pad2 = (n: number): string => String(n).padStart(2, '0');

/** Next run of a schedule as the Task Scheduler would report it (local `YYYY-MM-DDTHH:MM:SS`). */
function nextRun(schedule: ScheduleDto, now: Date = new Date()): string {
  const allowed =
    schedule.kind === 'weekly' ? new Set(schedule.days.map((d) => WEEKDAY_INDEX[d])) : null;
  for (let offset = 0; offset <= 7; offset += 1) {
    const at = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() + offset,
      schedule.hour,
      schedule.minute,
      0,
    );
    if (at.getTime() > now.getTime() && (allowed === null || allowed.has(at.getDay()))) {
      return `${at.getFullYear()}-${pad2(at.getMonth() + 1)}-${pad2(at.getDate())}T${pad2(at.getHours())}:${pad2(at.getMinutes())}:00`;
    }
  }
  return '';
}

interface Plan {
  id: string;
  items: PreviewItemDto[];
}

// ---- The mock --------------------------------------------------------------------------------

/** Un informe con la forma del contrato de `services/reports`. */
function crashPayload(id: string, kind: string): string {
  return JSON.stringify(
    {
      schema: 1,
      id,
      version: '0.5.0',
      install: 'installed',
      windows: 26200,
      arch: 'x86_64',
      lang: 'es',
      kind,
      place: 'crates/scanner/src/tree.rs:412',
      message: 'index out of bounds: the len is 3 but the index is 7',
    },
    null,
    2,
  );
}

export function createMockIpc(options: MockOptions = {}): MockIpc {
  const autoFinish = options.autoFinishScan ?? true;
  const CANDIDATES: readonly CandidateDto[] = [
    ...(options.example ? exampleCandidates() : BASE_CANDIDATES),
    ...(options.permanentDeleteCandidate ? [PERMANENT_CANDIDATE] : []),
    ...(options.elevatedCandidates ? ELEVATED_CANDIDATES : []),
  ];
  const elevationBlocked = options.elevationBlocked ?? false;
  let elevationOn = !elevationBlocked && (options.elevationAvailable ?? true);
  const { byId } = buildTree(options.example ?? false);
  const fileCount = [...byId.values()].filter((n) => n.kind === 'file').length;
  const protectedZones = (): ProtectedZoneDto[] =>
    (byId.get(0)?.children ?? [])
      .filter((n) => n.protected)
      .map((n) => ({
        node_id: n.id,
        name: n.name,
        path: `C:\\${n.name}`,
        name_es: 'Carpeta de Windows',
        name_en: 'Windows folder',
        on_disk: n.size,
        logical: n.size,
        is_dir: true,
      }));
  const calls: MockCall[] = [];
  const failOnce = new Map<CommandName, IpcError>();
  const failEvery = new Map<CommandName, IpcError>();
  const progressListeners = new Set<(event: ProgressEvent) => void>();
  const finishedListeners = new Set<(event: FinishedEvent) => void>();
  const savedListeners = new Set<(event: SavedEvent) => void>();
  const recommendationsListeners = new Set<(event: RecommendationsChangedEvent) => void>();
  const plans = new Map<string, Plan>();
  let busy = false;
  let portable = false;
  let portableScheduling = false;
  let portablePackage = false;
  let staleTasks = 0;
  let drives: DriveDto[] | null = null;
  let cloudStorage: CloudStorageDto = { roots: [] };
  let freeUpGroups: FreeUpDto['groups'] = [];
  let taskCounter = 0;
  const tasks = new Map<string, ScheduledDto>();
  const taskResults = new Map<string, Omit<TaskResultDto, 'seen'>>();
  /** `started_utc` of the last result marked as seen, per task. */
  const seenResults = new Map<string, string>();
  let dialog: DialogAnswer = 'accept';
  let scanCounter = 0;
  let currentScan = 0;
  let readableScan = 0;
  /** The scan under way is the map of a cloud drive, and the id of the last one. */
  let mapping = false;
  let cloudMap = 0;
  /** Lo limpiado sobre `cleanedScan`, como lo deduce el backend del registro de operaciones. */
  let cleanedScan = 0;
  let cleanedBytes = 0;
  const cleanedIds = new Set<number>();
  /** Drive of the scan in progress, and of the live tree in memory. */
  let currentLetter = '';
  let readableLetter = '';
  /** The tree in memory is a saved scan (REQ-083): read-only, nothing acts on it (REQ-084). */
  let readOnly = false;
  let readableFinishedAt = 0;
  /** Trees of other drives set aside, as the engine keeps them (0.4.2): by drive letter. */
  const parked = new Map<string, { id: number; readOnly: boolean; finishedAt: number }>();
  /** Makes another tree the readable one and sets aside the one it replaces. */
  const showTree = (letter: string, id: number, saved: boolean, finishedAt: number): void => {
    if (readableScan !== 0 && readableLetter !== letter) {
      parked.set(readableLetter, { id: readableScan, readOnly, finishedAt: readableFinishedAt });
    }
    parked.delete(letter);
    readableScan = id;
    readableLetter = letter;
    readOnly = saved;
    readableFinishedAt = finishedAt;
  };
  /** A tree set aside becomes the readable one when it is asked for by its id. */
  const showParked = (scanId: number): void => {
    for (const [letter, tree] of [...parked]) {
      if (tree.id === scanId) showTree(letter, tree.id, tree.readOnly, tree.finishedAt);
    }
  };
  const forgetSavedTrees = (): void => {
    for (const [letter, tree] of parked) if (tree.readOnly) parked.delete(letter);
    if (readOnly) readableScan = 0;
  };
  let nextSaveError: 'disk_full' | 'failed' | null = null;
  const savedScans = new Map<string, SavedScanDto>();
  /** Escaneos hechos con permisos de administrador. */
  const elevatedScans = new Set<number>();
  const totalSize = byId.get(0)?.size ?? 0;
  const savedScan = (letter: string, finishedAtMs: number): SavedScanDto => {
    const drive = DRIVES.find((d) => d.letter === letter);
    return {
      letter,
      finished_at_ms: finishedAtMs,
      elapsed_ms: 38_000,
      entries: byId.size,
      files: fileCount,
      logical_bytes: totalSize,
      allocated_bytes: totalSize,
      category_bytes: {
        logical: [0.35, 0.1, 0.12, 0, 0.08, 0.05, 0.3, 0].map((f) => Math.round(totalSize * f)),
        on_disk: [0.35, 0.1, 0.12, 0, 0.08, 0.05, 0.3, 0].map((f) => Math.round(totalSize * f)),
      },
      total_bytes: drive?.total_bytes ?? 0,
      free_bytes: drive?.free_bytes ?? 0,
      file_bytes: 3 * MIB,
      cleaned_bytes: 0,
      cleaned_items: 0,
    };
  };
  for (const letter of options.savedScans ?? []) {
    savedScans.set(letter, savedScan(letter, Date.now() - 3 * 24 * 3600 * 1000));
  }
  let planCounter = 0;
  let settings: Settings = {
    version: 7,
    markers: {},
    updates_enabled: true,
    language: 'es',
    theme: 'system',
    accent: 'spacewise',
    crash_reports: 'ask',
    material: 'solid',
    exclusions: [],
    welcome_seen: !(options.firstRun ?? false),
  };
  let history: ScanHistoryDto = mockHistory(options.example);
  let nextPickedFolder: string | null = null;
  // eslint-disable-next-line no-restricted-syntax -- dato simulado de Windows, no un estilo
  let windowsAccent: string | null = '#8764b8';
  let materialBlocked: AppearanceDto['blocked'] = null;
  const appearance = (): AppearanceDto => ({
    accent: windowsAccent,
    material: materialBlocked === null ? settings.material : 'solid',
    blocked: materialBlocked,
  });
  const appearanceListeners = new Set<(event: AppearanceDto) => void>();
  const tellAppearance = () => {
    appearanceListeners.forEach((handler) => {
      handler(appearance());
    });
  };
  let crashAvailable = true;
  let crashSaved = true;
  let crashes: CrashReportDto[] = [];
  const crashListeners = new Set<(event: CrashReportsDto) => void>();
  const updateListeners = new Set<(event: UpdateProgressEvent) => void>();
  const crashReports = (): CrashReportsDto => ({
    available: crashAvailable,
    permission: settings.crash_reports,
    saved: crashSaved,
    reports: structuredClone(crashes),
  });
  // Como el backend: responder o cambiar el permiso también avisa.
  const tellCrashes = () => {
    const dto = crashReports();
    crashListeners.forEach((handler) => {
      handler(dto);
    });
    return dto;
  };
  const addCrash = (kind: CrashReportDto['kind']) => {
    if (!crashAvailable || settings.crash_reports === 'never') return;
    const id = `${crashes.length + 1}`.padStart(32, '0');
    crashes.push({ id, kind, payload: crashPayload(id, kind) });
    if (settings.crash_reports === 'always') crashes = [];
    tellCrashes();
  };
  let availableUpdate: string | null = null;
  let expert = false;
  let searchCounter = 0;
  let lastSearch: DuplicatesDto | null = null;
  const allowed = new Set<number>();
  const approvedTools: ApprovedToolDto[] = structuredClone([...(options.approvedTools ?? [])]);
  const cleanupListeners = new Set<(event: CleanupProgressEvent) => void>();
  const outputListeners = new Set<(event: CleanupOutputEvent) => void>();
  const recycleBins: Record<string, RecycleBinDto> = structuredClone(
    options.recycleBins ?? { C: { bytes: 2 * GIB, items: 340, capacity: 12 * GIB } },
  );
  const duplicatesListeners = new Set<(event: DuplicatesProgressEvent) => void>();

  const enter = (command: CommandName, args: Record<string, unknown> = {}): void => {
    calls.push({ command, args });
    const once = failOnce.get(command);
    if (once) {
      failOnce.delete(command);
      throw once;
    }
    const always = failEvery.get(command);
    if (always) throw always;
  };
  const guardBusy = (): void => {
    if (busy) throw new IpcError('Busy', 'hay otra operación en curso');
  };
  const guardDialog = (): void => {
    if (dialog === 'cancel') throw new IpcError('Cancelled', 'cancelado por el usuario');
  };
  const guardPortable = (): void => {
    if (portable && !portableScheduling) {
      throw new IpcError(
        'UnsupportedInPortable',
        'la programación de tareas solo está disponible en la versión instalada',
      );
    }
  };
  const currentDrives = (): readonly DriveDto[] => drives ?? DRIVES;
  const safeRules = new Set(CANDIDATES.filter((c) => c.risk === 'seguro').map((c) => c.rule_id));
  const checkSchedule = (schedule: ScheduleDto): ScheduleDto => {
    range('hora', schedule.hour, 0, 23);
    range('minuto', schedule.minute, 0, 59);
    if (schedule.kind === 'weekly') {
      if (schedule.days.length < 1 || schedule.days.length > 7) {
        throw new IpcError('InvalidArgument', 'días fuera de rango');
      }
      return { ...schedule, days: [...new Set(schedule.days)] };
    }
    return { ...schedule };
  };
  /** Same checks as the backend: drive letter, `seguro` rules, brake bounds, preview keys. */
  const buildTask = (id: string, input: ScheduledInput): ScheduledDto => {
    if (!/^[A-Za-z]$/.test(input.drive)) {
      throw new IpcError('InvalidArgument', '«unidad» debe ser una sola letra (A-Z)');
    }
    const rules = input.rules ?? [];
    for (const rule of rules) {
      if (!safeRules.has(rule)) {
        throw new IpcError('InvalidArgument', `la regla ${rule} no es una regla seguro activa`);
      }
    }
    const previewBytes = input.preview_bytes ?? {};
    if (Object.keys(previewBytes).some((rule) => !rules.includes(rule))) {
      throw new IpcError(
        'InvalidArgument',
        'la vista previa trae una regla que la tarea no incluye',
      );
    }
    const schedule = checkSchedule(input.schedule);
    const brake = input.brake ?? { enabled: true, factor: 3, min_bytes: GIB, runs: 5 };
    range('factor', brake.factor, 1, 1000);
    range('ejecuciones', brake.runs, 1, 50);
    const mode = input.mode ?? 'scan_only';
    const preview = { ...previewBytes };
    let approval: ScheduledDto['approval'] = null;
    // Like `approve` in the backend: a «clean» task keeps what the preview of this session showed
    // for its rules, and nothing else.
    if (mode === 'clean') {
      if (input.plan_id === undefined) {
        throw new IpcError(
          'InvalidArgument',
          'para limpiar, la tarea necesita la vista previa de un análisis de esta sesión',
        );
      }
      const found = plans.get(input.plan_id);
      if (!found) throw new IpcError('Rejected', 'la vista previa ya no existe');
      const approved = found.items.filter((i) => rules.includes(i.rule_id));
      if (approved.length === 0) {
        throw new IpcError(
          'InvalidArgument',
          'la vista previa no tiene nada de las reglas elegidas',
        );
      }
      for (const item of approved) preview[item.rule_id] = 0;
      for (const item of approved) {
        preview[item.rule_id] = (preview[item.rule_id] ?? 0) + item.size_on_disk;
      }
      approval = {
        items: approved.length,
        bytes: approved.reduce((sum, i) => sum + i.size_on_disk, 0),
      };
    }
    return {
      id,
      mode,
      target: `${input.drive.toUpperCase()}:\\`,
      rules: [...rules],
      brake: { ...brake },
      preview_bytes: preview,
      approval,
      schedule,
      next_run: nextRun(schedule),
    };
  };
  const requireScan = (scanId: number): void => {
    if (cloudMap !== 0 && scanId === cloudMap) return;
    showParked(scanId);
    if (readableScan === 0) throw new IpcError('NoScan', 'no hay un análisis terminado');
    if (scanId !== readableScan) throw new IpcError('NotFound', 'el análisis ya no existe');
  };
  const requireCloud = (letter: string): void => {
    const drive = currentDrives().find((d) => d.letter === letter.toUpperCase());
    if (drive === undefined) throw new IpcError('NotFound', 'la unidad no está disponible');
    if (drive.cloud === undefined) {
      throw new IpcError('Rejected', 'no es una unidad en la nube');
    }
  };
  /** Like `require_live_scan` (REQ-084): only the live scan of this session can be acted on. */
  const requireLive = (scanId: number): void => {
    showParked(scanId);
    if (readableScan === 0 || scanId !== readableScan || readOnly) {
      throw new IpcError(
        'Rejected',
        'estos datos no son de un análisis hecho en esta sesión y pueden haber cambiado: vuelve a analizar para limpiar',
      );
    }
  };
  const range = (name: string, value: number, min: number, max: number): void => {
    if (!Number.isInteger(value) || value < min || value > max) {
      throw new IpcError('InvalidArgument', `${name} fuera de rango`);
    }
  };
  const plan = (planId: string): Plan => {
    const found = plans.get(planId);
    if (!found) throw new IpcError('Rejected', 'el plan no existe');
    return found;
  };
  const emitProgress = (partial: Partial<ProgressEvent> = {}): void => {
    const event: ProgressEvent = {
      scan_id: currentScan,
      entries: 1200,
      directories: 150,
      logical_bytes: 10 * GIB,
      allocated_bytes: 11 * GIB,
      access_denied: 3,
      categories: [6 * GIB, 0, 0, 0, 3 * GIB, 0, 2 * GIB, 0],
      elapsed_ms: 1500,
      top: [
        { name: 'Juegos', allocated_bytes: 6 * GIB, category: 'games' },
        { name: 'Users', allocated_bytes: 3 * GIB, category: 'personal' },
      ],
      done: false,
      cancelled: false,
      current_path: 'D:\\Juegos\\Steam\\steamapps\\common',
      ...partial,
    };
    progressListeners.forEach((handler) => {
      handler(event);
    });
  };
  const finishScan = (
    outcome: ScanOutcome = 'completed',
    message?: string,
    reason?: FinishedEvent['reason'],
  ): void => {
    const finishedAt = Date.now();
    const saveError = outcome === 'completed' ? nextSaveError : null;
    if (outcome === 'completed' && mapping) {
      cloudMap = currentScan;
    } else if (outcome === 'completed') {
      showTree(currentLetter, currentScan, false, finishedAt);
      nextSaveError = null;
    }
    emitProgress({ done: true, cancelled: outcome === 'cancelled', current_path: undefined });
    const event: FinishedEvent = {
      scan_id: currentScan,
      outcome,
      entries: outcome === 'completed' ? byId.size : 0,
      files: outcome === 'completed' ? fileCount : 0,
      elapsed_ms: 38_000,
      finished_at_ms: finishedAt,
      elevated: elevatedScans.has(currentScan),
      ...(message === undefined ? {} : { message }),
      ...(reason === undefined ? {} : { reason }),
    };
    finishedListeners.forEach((handler) => {
      handler(event);
    });
    if (outcome !== 'completed' || mapping) return;
    // Como el backend: el escaneo se guarda después de avisar que terminó (REQ-082).
    if (saveError === null) savedScans.set(currentLetter, savedScan(currentLetter, finishedAt));
    const saved: SavedEvent = {
      scan_id: currentScan,
      ...(saveError === null ? {} : { save_error: saveError }),
    };
    savedListeners.forEach((handler) => {
      handler(saved);
    });
  };

  const report = (
    planId: string,
    items: CleanItemDto[],
    dryRun: boolean,
    permanent: Set<number>,
  ): CleanReportDto => {
    const sum = (pick: (i: CleanItemDto) => boolean): number =>
      items.filter(pick).reduce((total, i) => total + i.size_on_disk, 0);
    const freed = dryRun ? 0 : sum((i) => i.action !== 'recycle' || permanent.has(i.id));
    return {
      plan_id: planId,
      dry_run: dryRun,
      items,
      cancelled: false,
      lock_was_abandoned: false,
      log_errors: 0,
      freed_bytes: freed,
      moved_to_recycle_bin_bytes: dryRun ? 0 : sum((i) => i.action === 'recycle'),
      gain: { kind: freed > 0 ? 'measured' : 'none', bytes: freed, incomplete: false },
    };
  };

  /**
   * A Recycle Bin report for these items, with the engine's tokens. `kept` is what stayed inside a
   * folder (excluded or protected entries): the folder stays and only the rest goes, as the
   * engine does.
   */
  const recycledReport = (
    items: { node_id: number; path: string; size: number; kept?: number; keptEntries?: number }[],
  ) => {
    const report: ManualReportDto = {
      items: items.map((i) => {
        const kept = i.kept ?? 0;
        return kept > 0
          ? {
              node_id: i.node_id,
              path: i.path,
              size_on_disk: i.size,
              result: 'contents_moved_to_recycle_bin',
              contents_recycled: 1,
              contents_kept: i.keptEntries ?? 1,
              contents_failed: 0,
              kept_bytes: kept,
              failed_bytes: 0,
            }
          : {
              node_id: i.node_id,
              path: i.path,
              size_on_disk: i.size,
              result: 'moved_to_recycle_bin',
              kept_bytes: 0,
              failed_bytes: 0,
            };
      }),
      cancelled: false,
      lock_was_abandoned: false,
      log_errors: 0,
      moved_to_recycle_bin_bytes: items.reduce((sum, i) => sum + i.size - (i.kept ?? 0), 0),
      kept_bytes: items.reduce((sum, i) => sum + (i.kept ?? 0), 0),
    };
    return report;
  };
  /** Excluded or protected entries below `node` that a send would leave in place (topmost only). */
  const keptBelow = (node: TreeNode): { bytes: number; entries: number } =>
    node.children.reduce(
      (acc, child) => {
        if (child.protected || mockIsExcluded(child.path, settings.exclusions)) {
          return { bytes: acc.bytes + child.size, entries: acc.entries + 1 };
        }
        const inner = keptBelow(child);
        return { bytes: acc.bytes + inner.bytes, entries: acc.entries + inner.entries };
      },
      { bytes: 0, entries: 0 },
    );
  /** Path of a node of the simulated tree. */
  const pathOf = (id: number): string => {
    const names: string[] = [];
    const walk = (node: TreeNode, trail: string[]): boolean => {
      if (node.id === id) {
        names.push(...trail, node.name);
        return true;
      }
      return node.children.some((c) => walk(c, [...trail, node.name]));
    };
    const root = byId.get(0);
    if (root) walk(root, []);
    return names.join('\\').replace('C:\\\\', 'C:\\');
  };
  /** Two groups; one copy of the first is in Downloads (personal data, needs expert mode). */
  const userDir = options.example ? EXAMPLE_DIR : USER_DIR;
  const [trip, photos] = options.example ? ['video-2025', 'photos'] : ['viaje', 'fotos'];
  const duplicateGroups = (): DuplicatesDto['groups'] => {
    const day = 86_400_000;
    const base = Date.UTC(2026, 10, 2, 9, 30);
    return [
      {
        size: 700 * MIB,
        recoverable: 1400 * MIB,
        copies: [
          { node_id: 101, path: `D:\\Videos\\${trip}.mp4`, on_disk: 700 * MIB, modified_ms: base },
          {
            node_id: 102,
            path: `${userDir}\\Downloads\\${trip}.mp4`,
            on_disk: 700 * MIB,
            modified_ms: base + day,
            tier: 'user_data',
          },
          {
            node_id: 103,
            path: `${userDir}\\AppData\\Local\\Temp\\${trip} (1).mp4`,
            on_disk: 700 * MIB,
            modified_ms: base + 2 * day,
          },
        ],
      },
      {
        size: 12 * MIB,
        recoverable: 12 * MIB,
        copies: [
          { node_id: 201, path: `D:\\Backup\\${photos}.zip`, on_disk: 12 * MIB, modified_ms: base },
          {
            node_id: 202,
            path: `D:\\Backup\\${photos} (2).zip`,
            on_disk: 12 * MIB,
            modified_ms: base,
          },
        ],
      },
    ];
  };

  const raw: IpcApi = {
    listDrives() {
      enter('list_drives');
      return Promise.resolve(currentDrives().map((d) => ({ ...d })));
    },
    startScan(letter) {
      enter('start_scan', { letter });
      if (!/^[A-Za-z]$/.test(letter)) throw new IpcError('InvalidArgument', 'letra no válida');
      const drive = currentDrives().find((d) => d.letter === letter.toUpperCase());
      if (drive === undefined) {
        throw new IpcError('NotFound', 'la unidad no está disponible');
      }
      guardBusy();
      scanCounter += 1;
      currentScan = scanCounter;
      currentLetter = letter.toUpperCase();
      mapping = false;
      if (autoFinish)
        queueMicrotask(() => {
          finishScan('completed');
        });
      return Promise.resolve({ scan_id: currentScan });
    },
    startCloudScan(letter) {
      enter('start_cloud_scan', { letter });
      requireCloud(letter);
      guardBusy();
      scanCounter += 1;
      currentScan = scanCounter;
      mapping = true;
      if (autoFinish)
        queueMicrotask(() => {
          finishScan('completed');
        });
      return Promise.resolve({ scan_id: currentScan });
    },
    startScanElevated(letter) {
      enter('start_scan_elevated', { letter });
      if (currentDrives().find((d) => d.letter === letter.toUpperCase())?.class === 'network') {
        throw new IpcError(
          'Rejected',
          'una unidad de red se analiza sin permisos de administrador',
        );
      }
      const fs = currentDrives().find((d) => d.letter === letter.toUpperCase())?.filesystem ?? '';
      if (fs !== '' && fs.toUpperCase() !== 'NTFS') {
        throw new IpcError('Rejected', 'no es NTFS; se analiza sin permisos de administrador');
      }
      if (dialog === 'cancel') throw new IpcError('Cancelled', 'cancelado por el usuario');
      // `startScan` avisa del final en una microtarea: la marca va antes.
      const started = raw.startScan(letter);
      elevatedScans.add(currentScan);
      return started;
    },
    elevationAvailable() {
      enter('elevation_available');
      return Promise.resolve(elevationOn);
    },
    elevationStatus() {
      enter('elevation_status');
      if (elevationBlocked) return Promise.resolve('open_folder');
      return Promise.resolve(elevationOn ? 'ready' : 'missing');
    },
    runElevatedRules(scanId, candidateIds) {
      enter('run_elevated_rules', { scanId, candidateIds });
      if (candidateIds.length === 0 || new Set(candidateIds).size !== candidateIds.length) {
        throw new IpcError('InvalidArgument', 'ids vacíos o repetidos');
      }
      requireLive(scanId);
      const rules = new Map<string, number>();
      for (const cid of candidateIds) {
        const c = CANDIDATES.find((x) => x.id === cid);
        if (!c) throw new IpcError('NotFound', 'candidato desconocido');
        if (c.actionability.kind !== 'elevated') {
          throw new IpcError('Rejected', 'este candidato no necesita permisos de administrador');
        }
        rules.set(c.rule_id, (rules.get(c.rule_id) ?? 0) + c.freeable_bytes);
      }
      guardBusy();
      guardDialog();
      const items = [...rules].map(([rule_id, bytes]) => ({
        rule_id,
        result: 'done' as const,
        freed_bytes: bytes,
        deleted: 10,
        kept: 0,
        failed: 0,
      }));
      // El ayudante limpia la regla entera: un encargo a medias se rechaza.
      if (
        CANDIDATES.some(
          (c) =>
            c.actionability.kind === 'elevated' &&
            rules.has(c.rule_id) &&
            !candidateIds.includes(c.id),
        )
      ) {
        throw new IpcError('Rejected', 'una limpieza de administrador va entera');
      }
      const freed = items.reduce((sum, i) => sum + i.freed_bytes, 0);
      const report: ElevatedReportDto = {
        items,
        freed_bytes: freed,
        gain: { kind: freed > 0 ? 'measured' : 'none', bytes: freed, incomplete: false },
      };
      return Promise.resolve(report);
    },
    cancelScan(scanId) {
      enter('cancel_scan', { scanId });
      if (scanId !== currentScan) throw new IpcError('NotFound', 'no es el análisis en curso');
      return Promise.resolve();
    },
    getNode(scanId, nodeId, depth, small) {
      enter('get_node', { scanId, nodeId, depth });
      // The list of small items has one level: `depth` does not apply to it (REQ-024).
      if (depth !== undefined && small !== true) range('depth', depth, MIN_DEPTH, MAX_DEPTH);
      requireScan(scanId);
      const node = byId.get(nodeId);
      if (!node) throw new IpcError('NotFound', 'el nodo no existe en este análisis');
      const excluded = (path: string) => mockIsExcluded(path, settings.exclusions);
      const root = toView(node, small === true ? 1 : (depth ?? DEFAULT_DEPTH), excluded);
      if (small === true) {
        root.children = root.children?.map((c) => toView(byId.get(c.id) ?? node, 0, excluded));
      }
      const view: ExplorerView = { version: 1, root };
      return Promise.resolve(view);
    },
    getRecommendations(scanId, offset, limit) {
      enter('get_recommendations', { scanId, offset, limit });
      range('limit', limit, 1, MAX_PAGE_LIMIT);
      range('offset', offset, 0, 1_000_000);
      requireScan(scanId);
      return Promise.resolve({
        scan_id: scanId,
        total: CANDIDATES.length,
        offset,
        total_freeable_bytes: CANDIDATES.reduce((s, c) => s + c.freeable_bytes, 0),
        items: CANDIDATES.slice(offset, offset + limit).map((c) => ({ ...c })),
        protected_zones: protectedZones(),
        ...(readOnly ? { estimated_from_ms: readableFinishedAt } : {}),
        disabled: [
          {
            id: 'regla-sin-marcador',
            reason: 'El marcador {SteamLibrary} no tiene valor.',
            marker: 'SteamLibrary',
          },
        ],
      });
    },
    getSettings() {
      enter('get_settings');
      const dto: SettingsDto = {
        settings,
        read_only: false,
        rejected: null,
        portable,
        keeps_scheduled: portable && !portableScheduling,
        scheduling: !portable || portableScheduling,
      };
      return Promise.resolve(dto);
    },
    setSettings(next) {
      enter('set_settings', { settings: next });
      if (Object.keys(next.markers).length > 16) {
        throw new IpcError('InvalidArgument', 'demasiados marcadores');
      }
      // Like the backend: the page keeps a stored marker folder or removes it; a new one only
      // enters through `pickMarkerFolder`.
      if (Object.entries(next.markers).some(([name, value]) => settings.markers[name] !== value)) {
        throw new IpcError(
          'InvalidArgument',
          'la carpeta de un marcador solo se cambia con el selector de carpetas',
        );
      }
      if (typeof next.updates_enabled !== 'boolean') {
        throw new IpcError('InvalidArgument', 'ajuste de actualizaciones no válido');
      }
      if (next.exclusions.length > 100) {
        throw new IpcError(
          'InvalidArgument',
          `hay ${next.exclusions.length} exclusiones y el máximo es 100`,
        );
      }
      const bad = next.exclusions.findIndex(
        (p) => !/^([a-zA-Z]:|\\\\|%[A-Za-z()0-9]+%|\*\*)/.test(p.trim()) || p.length > 512,
      );
      if (bad >= 0) {
        throw new IpcError(
          'InvalidArgument',
          `las exclusiones no son válidas: exclusión ${bad + 1}: no es una ruta absoluta`,
        );
      }
      const previous = settings.exclusions;
      const material = settings.material;
      settings = {
        version: next.version,
        markers: { ...next.markers },
        updates_enabled: next.updates_enabled,
        language: next.language,
        theme: next.theme,
        accent: next.accent,
        // Como el backend: el permiso solo cambia por sus propias órdenes.
        crash_reports: settings.crash_reports,
        material: next.material,
        exclusions: next.exclusions.map((p) => p.trim().replace(/\//g, '\\').replace(/\\+$/, '')),
        // Como el backend: una vez cerrada, la bienvenida no vuelve.
        welcome_seen: settings.welcome_seen || next.welcome_seen,
      };
      if (material !== settings.material) tellAppearance();
      // REQ-097: como el backend, otras exclusiones recalculan las recomendaciones en memoria (aquí
      // no cambian: los ids quedan igual) y las vistas previas guardadas dejan de valer.
      const changed =
        previous.length !== settings.exclusions.length ||
        previous.some((p, i) => p !== settings.exclusions[i]);
      if (changed) {
        plans.clear();
        if (readableScan !== 0) {
          const event: RecommendationsChangedEvent = {
            scan_id: readableScan,
            ids: CANDIDATES.map((_, i) => i),
          };
          recommendationsListeners.forEach((handler) => {
            handler(event);
          });
        }
      }
      return Promise.resolve({
        settings,
        read_only: false,
        rejected: null,
        portable,
        keeps_scheduled: portable && !portableScheduling,
        scheduling: !portable || portableScheduling,
      });
    },
    pickMarkerFolder(marker) {
      enter('pick_marker_folder', { marker });
      if (marker !== 'Projects' && marker !== 'SteamLibrary') {
        throw new IpcError('InvalidArgument', `el marcador ${marker} no existe`);
      }
      const folder = nextPickedFolder;
      nextPickedFolder = null;
      if (folder !== null)
        settings = { ...settings, markers: { ...settings.markers, [marker]: folder } };
      return Promise.resolve({
        picked: folder !== null,
        settings: {
          settings,
          read_only: false,
          rejected: null,
          portable,
          keeps_scheduled: portable && !portableScheduling,
          scheduling: !portable || portableScheduling,
        },
      });
    },
    deleteLocalData() {
      enter('delete_local_data');
      guardBusy();
      savedScans.clear();
      forgetSavedTrees();
      history = { volumes: [] };
      return Promise.resolve({
        removed_files: 4,
        removed_dirs: 2,
        failed_count: 0,
        failed: [],
        tasks_removed: 1,
        tasks_failed_count: 0,
        tasks_failed: [],
      });
    },
    buildPreview(scanId, candidateIds) {
      enter('build_preview', { scanId, candidateIds });
      if (candidateIds.length === 0 || new Set(candidateIds).size !== candidateIds.length) {
        throw new IpcError('InvalidArgument', 'ids vacíos o repetidos');
      }
      requireLive(scanId);
      const skipped: PreviewSkippedDto[] = [];
      const contained: PreviewContainedDto[] = [];
      const items: PreviewItemDto[] = [];
      // Como el backend: solo una limpieza de carpeta que entra en el plan absorbe lo que contiene.
      const outerFolder = (id: number): number | undefined => {
        let found: number | undefined;
        for (let at = CANDIDATES[id]?.nested_in; at !== undefined; at = CANDIDATES[at]?.nested_in) {
          if (candidateIds.includes(at) && CANDIDATES[at]?.method !== 'command') found = at;
        }
        return found;
      };
      for (const cid of candidateIds) {
        const c = CANDIDATES[cid];
        if (!c) throw new IpcError('NotFound', 'candidato desconocido');
        if (c.actionability.kind !== 'executable') {
          throw new IpcError('Rejected', 'este candidato no se puede ejecutar');
        }
        const missing = options.missingTools?.[c.rule_id];
        if (c.method === 'command' && missing !== undefined) {
          // Como el backend: la regla queda fuera con su motivo y el resto sigue.
          skipped.push({
            candidate_id: c.id,
            rule_id: c.rule_id,
            reason: 'tool_not_found',
            tool: missing,
          });
          continue;
        }
        const inside = outerFolder(cid);
        if (inside !== undefined) {
          contained.push({ candidate_id: cid, inside });
          continue;
        }
        const item: PreviewItemDto = {
          id: items.length,
          candidate_id: c.id,
          rule_id: c.rule_id,
          path: c.path,
          size_on_disk: c.freeable_bytes,
          action: c.method === 'command' ? 'command' : 'recycle',
          permanent_allowed: c.permanent_delete_allowed,
        };
        if (c.method === 'command') {
          // Aprobada una vez, la herramienta ya no vuelve a preguntar.
          const asks = c.id === UNKNOWN_TOOL_ID && !allowed.has(c.id);
          item.command = {
            command_line: `herramienta-${c.rule_id} --limpiar`,
            manual_line: `& 'C:\\Program Files\\herramientas\\${c.rule_id}.exe' --limpiar`,
            tool: c.rule_id.split('-').at(-1)!,
            exe: `C:\\Program Files\\herramientas\\${c.rule_id}.exe`,
            verification: asks ? 'unknown' : 'verified',
            ...(asks ? { reason: 'firma no reconocida' } : {}),
          };
        }
        items.push(item);
      }
      let planId = '';
      if (items.length > 0) {
        planCounter += 1;
        planId = `plan-${planCounter}`;
        plans.set(planId, { id: planId, items });
      }
      const dto: PreviewDto = {
        plan_id: planId,
        items,
        total_bytes: items.reduce((s, i) => s + i.size_on_disk, 0),
        ...(skipped.length > 0 ? { skipped } : {}),
        ...(contained.length > 0 ? { contained } : {}),
      };
      return Promise.resolve(dto);
    },
    getPlanFiles(planId, itemId, query, offset, limit) {
      enter('get_plan_files', { planId, itemId, query, offset, limit });
      const item = plan(planId).items.find((i) => i.id === itemId);
      if (!item || item.command) throw new IpcError('Rejected', 'ese elemento no tiene lista');
      // Tres archivos que suman la cifra de la fila y una carpeta protegida que se queda.
      const part = Math.floor(item.size_on_disk / 4);
      const all: PlanFileDto[] = [
        { folder: '', name: 'indice.db', dir: false, bytes: part },
        { folder: '', name: '.git', dir: true, bytes: 0, why: 'protected' },
        { folder: 'datos', name: 'bloque-1.bin', dir: false, bytes: item.size_on_disk - 2 * part },
        { folder: 'datos', name: 'bloque-2.bin', dir: false, bytes: part },
      ];
      const found = all.filter((f) =>
        `${f.folder}\\${f.name}`.toLowerCase().includes(query.toLowerCase()),
      );
      const sum = (files: PlanFileDto[]) => files.reduce((total, f) => total + f.bytes, 0);
      return Promise.resolve({
        scanned_at_ms: Date.UTC(2026, 11, 14, 15, 40),
        total: all.length,
        bytes: sum(all),
        unreadable: 0,
        matched: found.length,
        matched_bytes: sum(found),
        offset,
        items: found.slice(offset, offset + limit),
      });
    },
    dryRun(planId) {
      enter('dry_run', { planId });
      const stored = plan(planId);
      guardBusy();
      const items: CleanItemDto[] = stored.items.map((i) => ({
        id: i.id,
        rule_id: i.rule_id,
        path: i.path,
        size_on_disk: i.size_on_disk,
        action: i.action,
        ...(i.command ? { command_line: i.command.command_line } : {}),
        result: 'dry_run',
        bin_overflowed: false,
      }));
      return Promise.resolve(report(planId, items, true, new Set()));
    },
    runCleanup(planId, candidateIds, permanentIds) {
      enter('run_cleanup', { planId, candidateIds, permanentIds });
      const stored = plan(planId);
      guardBusy();
      const ids = stored.items.map((i) => i.id).sort((a, b) => a - b);
      const asked = [...candidateIds].sort((a, b) => a - b);
      if (ids.length !== asked.length || ids.some((id, n) => id !== asked[n])) {
        throw new IpcError('Rejected', 'la orden no coincide con el plan');
      }
      const permanent = new Set(permanentIds);
      for (const id of permanent) {
        const item = stored.items.find((i) => i.id === id);
        if (!item?.permanent_allowed) {
          throw new IpcError('Rejected', 'el borrado permanente no está permitido');
        }
      }
      guardDialog();
      const items: CleanItemDto[] = stored.items.map((i) => {
        const action = permanent.has(i.id) ? 'permanent_delete' : i.action;
        return {
          id: i.id,
          rule_id: i.rule_id,
          path: i.path,
          size_on_disk: i.size_on_disk,
          action,
          ...(i.command ? { command_line: i.command.command_line } : {}),
          result:
            action === 'recycle'
              ? 'moved_to_recycle_bin'
              : action === 'command'
                ? 'command_ran'
                : 'freed',
          // Una herramienta libera menos que su estimación: la cifra exacta es la medida.
          disk_freed:
            action === 'recycle'
              ? 0
              : action === 'command'
                ? Math.round(i.size_on_disk * 0.6)
                : i.size_on_disk,
          bin_overflowed: false,
        };
      });
      stored.items.forEach((item, done) => {
        for (const handler of cleanupListeners) {
          handler({
            plan_id: planId,
            done,
            total: stored.items.length,
            id: item.id,
            rule_id: item.rule_id,
            ...(done > 0 ? { finished: items[done - 1]! } : {}),
          });
        }
        if (item.command === undefined) return;
        for (const handler of outputListeners) {
          handler({ plan_id: planId, id: item.id, lines: ['Limpiando la caché'], freed: 0 });
        }
      });
      for (const i of stored.items) cleanedIds.add(i.candidate_id);
      const bin = recycleBins['C'];
      const moved = items.filter((i) => i.action === 'recycle');
      if (bin) {
        bin.bytes += moved.reduce((sum, i) => sum + i.size_on_disk, 0);
        bin.items += moved.length;
      }
      cleanedBytes += items
        .filter((i) => i.action !== 'command')
        .reduce((sum, i) => sum + i.size_on_disk, 0);
      cleanedScan = readableScan;
      return Promise.resolve(report(planId, items, false, permanent));
    },
    cancelCleanup() {
      enter('cancel_cleanup');
      if (!busy) throw new IpcError('NotFound', 'no hay una limpieza en curso');
      return Promise.resolve();
    },
    confirmUnknownTool(planId, toolId) {
      enter('confirm_unknown_tool', { planId, toolId });
      const stored = plan(planId);
      const item = stored.items.find((i) => i.id === toolId);
      if (item?.command?.verification !== 'unknown') {
        throw new IpcError('Rejected', 'la herramienta no pide aprobación');
      }
      guardDialog();
      allowed.add(item.candidate_id);
      return Promise.resolve();
    },
    listApprovedTools() {
      enter('list_approved_tools');
      return Promise.resolve(structuredClone(approvedTools));
    },
    revokeApprovedTool(approvalId) {
      enter('revoke_approved_tool', { approvalId });
      const at = approvedTools.findIndex((tool) => tool.id === approvalId);
      if (at < 0) throw new IpcError('NotFound', 'ese permiso ya no está');
      approvedTools.splice(at, 1);
      return Promise.resolve();
    },
    getRecycleBin(letter) {
      enter('get_recycle_bin', { letter });
      return Promise.resolve(structuredClone(recycleBins[letter] ?? null));
    },
    emptyRecycleBin(letter) {
      enter('empty_recycle_bin', { letter });
      const bin = recycleBins[letter];
      if (!bin) throw new IpcError('Rejected', 'ese disco no tiene una Papelera propia');
      guardBusy();
      guardDialog();
      recycleBins[letter] = { ...bin, bytes: 0, items: 0 };
      const kind = bin.items > 0 ? 'measured' : 'none';
      return Promise.resolve({ ...bin, gain: { kind, bytes: bin.bytes, incomplete: false } });
    },
    getOplog(letter, offset, limit) {
      enter('get_oplog', { letter, offset, limit });
      range('limit', limit, 1, MAX_PAGE_LIMIT);
      range('offset', offset, 0, 1_000_000);
      guardBusy();
      // Mismos campos que escribe el registro real (`crates/cleaner/src/oplog.rs`), el más nuevo primero.
      // Cinco elementos por limpieza; las más viejas, de antes de la 0.4, van por días.
      const all: OplogRecord[] = Array.from({ length: OPLOG_TOTAL }, (_, n) => ({
        ...(n < 15 ? { run_id: `limpieza-${Math.floor(n / 5)}` } : {}),
        time: `2026-11-${String(28 - Math.floor(n / 3)).padStart(2, '0')}T1${n % 3}:00:00Z`,
        rule: CANDIDATES[Math.floor(n / 3) % CANDIDATES.length]?.rule_id ?? 'desconocida',
        path: `${userDir}\\AppData\\Local\\Temp\\item-${n}`,
        size: (n + 1) * 37 * 1024 * 1024,
        action: 'recycle',
        result: n % 7 === 0 ? 'skipped:in_use' : 'moved_to_recycle_bin',
        dry_run: false,
      }));
      const runs: OplogRun[] = [];
      for (const record of letter === null || letter === 'C' ? all : []) {
        const day = record['run_id'] === undefined;
        const id = String(day ? String(record['time']).slice(0, 10) : record['run_id']);
        const last = runs.at(-1);
        if (last?.id === id) last.records.push(record);
        else runs.push({ id, day, records: [record] });
      }
      const end = offset + limit;
      return Promise.resolve({
        total: runs.length,
        offset,
        ...(end < runs.length ? { next: end } : {}),
        runs: runs.slice(offset, end),
        rules: CANDIDATES.flatMap((c) =>
          c.name_es !== undefined && c.name_en !== undefined
            ? [{ rule_id: c.rule_id, name_es: c.name_es, name_en: c.name_en }]
            : [],
        ),
      });
    },
    exportOplog() {
      enter('export_oplog');
      guardBusy();
      if (dialog === 'cancel') return Promise.resolve({ exported: false, lines: 0 });
      return Promise.resolve({ exported: true, lines: OPLOG_TOTAL });
    },
    getCleanupBusy() {
      enter('get_cleanup_busy');
      return Promise.resolve(busy);
    },
    openSettings(candidateId) {
      enter('open_settings', { candidateId });
      if (readableScan === 0 || readOnly) requireLive(-1);
      const found = CANDIDATES.find((c) => c.id === candidateId);
      if (!found) throw new IpcError('NotFound', `el candidato ${candidateId} no existe`);
      if (!found.has_settings_action) {
        throw new IpcError(
          'Rejected',
          'este candidato no tiene una página de Configuración asociada',
        );
      }
      return Promise.resolve();
    },
    openInExplorer(scanId, nodeId) {
      enter('open_in_explorer', { scanId, nodeId });
      requireScan(scanId);
      if (!byId.has(nodeId)) throw new IpcError('NotFound', 'el nodo no existe en este análisis');
      return Promise.resolve();
    },
    appReady() {
      enter('app_ready');
      return Promise.resolve();
    },
    openReleasesPage() {
      enter('open_releases_page');
      if (!portable) {
        throw new IpcError(
          'Rejected',
          'la versión instalada se actualiza desde la propia aplicación',
        );
      }
      return Promise.resolve();
    },
    openRecycleBin() {
      enter('open_recycle_bin');
      return Promise.resolve();
    },
    openCloudStorage(letter) {
      enter('open_cloud_storage', { letter });
      requireCloud(letter);
      return Promise.resolve();
    },
    listScheduled() {
      enter('list_scheduled');
      guardPortable();
      return Promise.resolve([...tasks.values()].map((t) => structuredClone(t)));
    },
    createScheduled(input) {
      enter('create_scheduled', { input });
      guardPortable();
      // Like the backend: saving a task that cleans asks in a native window.
      if (input.mode === 'clean') guardDialog();
      taskCounter += 1;
      const task = buildTask(`tarea-${taskCounter}`, input);
      tasks.set(task.id, task);
      return Promise.resolve(structuredClone(task));
    },
    updateScheduled(taskId, input) {
      enter('update_scheduled', { taskId, input });
      guardPortable();
      if (!tasks.has(taskId)) throw new IpcError('NotFound', 'la tarea no existe');
      if (input.mode === 'clean') guardDialog();
      const task = buildTask(taskId, input);
      tasks.set(taskId, task);
      return Promise.resolve(structuredClone(task));
    },
    deleteScheduled(taskId) {
      enter('delete_scheduled', { taskId });
      guardPortable();
      if (!tasks.delete(taskId)) throw new IpcError('NotFound', 'la tarea no existe');
      taskResults.delete(taskId);
      seenResults.delete(taskId);
      return Promise.resolve();
    },
    getScheduledResult(taskId) {
      enter('get_scheduled_result', { taskId });
      guardPortable();
      if (!/^[A-Za-z0-9_-]{1,64}$/.test(taskId)) {
        throw new IpcError('InvalidArgument', '«tarea» no es un identificador válido');
      }
      const result = taskResults.get(taskId);
      if (!result) return Promise.resolve(null);
      return Promise.resolve({
        ...structuredClone(result),
        seen: seenResults.get(taskId) === result.started_utc,
      });
    },
    markScheduledResultSeen(taskId) {
      enter('mark_scheduled_result_seen', { taskId });
      guardPortable();
      if (!/^[A-Za-z0-9_-]{1,64}$/.test(taskId)) {
        throw new IpcError('InvalidArgument', '«tarea» no es un identificador válido');
      }
      const result = taskResults.get(taskId);
      if (!result) throw new IpcError('NotFound', 'la tarea todavía no tiene resultados');
      seenResults.set(taskId, result.started_utc);
      return Promise.resolve();
    },
    checkForUpdate() {
      enter('check_for_update');
      const base: UpdateInfoDto = {
        status: 'up_to_date',
        version: null,
        notes: null,
        portable,
        releases_url: null,
        portable_package: false,
        message: null,
      };
      // Switch off: no "request" is made, like the real command (REQ-048).
      if (!settings.updates_enabled) return Promise.resolve({ ...base, status: 'disabled' });
      if (availableUpdate === null) return Promise.resolve(base);
      return Promise.resolve({
        ...base,
        status: 'available',
        version: availableUpdate,
        notes: 'Novedades de prueba',
        releases_url: portable ? 'https://github.com/ZahiriNatZuke/spacewise/releases' : null,
        portable_package: portable && portablePackage,
      });
    },
    getScanHistory() {
      enter('get_scan_history');
      const answer = structuredClone(history);
      // Como el backend, el último extracto es el del último análisis guardado de cada disco.
      for (const volume of answer.volumes) {
        const saved = savedScans.get(volume.letter);
        const last = volume.points.at(-1);
        if (saved === undefined || last === undefined) continue;
        const shift = saved.finished_at_ms - last.taken_at_ms;
        for (const point of volume.points) point.taken_at_ms += shift;
        if (volume.growth !== undefined) {
          volume.growth.from_ms += shift;
          volume.growth.to_ms += shift;
        }
      }
      // Con un análisis en memoria (siempre de C), cada carpeta que cambió dice dónde está.
      const here = readableScan === 0 ? undefined : answer.volumes.find((v) => v.letter === 'C');
      if (here !== undefined) {
        here.scan_id = readableScan;
        for (const folder of [...(here.growth?.grew ?? []), ...(here.growth?.shrank ?? [])]) {
          const nodes: number[] = [];
          let at = byId.get(0);
          for (const name of folder.path.split('\\')) {
            at = at?.children?.find((child) => child.name === name);
            if (at === undefined) break;
            nodes.push(at.id);
          }
          if (at !== undefined) folder.nodes = nodes;
        }
      }
      return Promise.resolve(answer);
    },
    installUpdate() {
      enter('install_update');
      if (!settings.updates_enabled) {
        throw new IpcError('Rejected', 'las actualizaciones están apagadas en Ajustes');
      }
      if (portable && !portablePackage) {
        throw new IpcError(
          'UnsupportedInPortable',
          'esta versión no trae el paquete portable firmado: descarga la nueva desde la página de versiones',
        );
      }
      if (availableUpdate === null) {
        throw new IpcError('Rejected', 'no hay una versión nueva para instalar');
      }
      if (dialog === 'cancel') throw new IpcError('Cancelled', 'actualización cancelada');
      availableUpdate = null;
      // As the engine does: the first notice goes out once the person said yes.
      for (const handler of updateListeners) {
        handler({ phase: 'downloading', received: 0, total: null });
      }
      return Promise.resolve();
    },
    getCleanedSince(scanId) {
      enter('get_cleaned_since', { scanId });
      requireScan(scanId);
      const here = cleanedScan === scanId;
      return Promise.resolve({
        scan_id: scanId,
        ids: here ? [...cleanedIds].sort((a, b) => a - b) : [],
        bytes: here ? cleanedBytes : 0,
        freed_by_category: [0, 0, 0, 0, 0, 0, 0, 0],
      });
    },
    listSavedScans() {
      enter('list_saved_scans');
      return Promise.resolve(
        DRIVES.flatMap((d) => {
          const saved = savedScans.get(d.letter);
          return saved === undefined ? [] : [structuredClone(saved)];
        }),
      );
    },
    loadSavedScan(letter) {
      enter('load_saved_scan', { letter });
      if (!/^[A-Za-z]$/.test(letter)) throw new IpcError('InvalidArgument', 'letra no válida');
      const upper = letter.toUpperCase();
      guardBusy();
      const saved = savedScans.get(upper);
      if (saved === undefined) {
        throw new IpcError('NotFound', 'no hay un escaneo guardado de esta unidad');
      }
      if (
        readableScan !== 0 &&
        readableLetter === upper &&
        readableFinishedAt === saved.finished_at_ms
      ) {
        return Promise.resolve({
          scan_id: readableScan,
          read_only: readOnly,
          finished_at_ms: saved.finished_at_ms,
          elevated: elevatedScans.has(readableScan),
        });
      }
      const aside = parked.get(upper);
      if (aside !== undefined && aside.finishedAt === saved.finished_at_ms) {
        showTree(upper, aside.id, aside.readOnly, aside.finishedAt);
        return Promise.resolve({
          scan_id: aside.id,
          read_only: aside.readOnly,
          finished_at_ms: aside.finishedAt,
          elevated: elevatedScans.has(aside.id),
        });
      }
      scanCounter += 1;
      showTree(upper, scanCounter, true, saved.finished_at_ms);
      return Promise.resolve({
        scan_id: readableScan,
        read_only: true,
        finished_at_ms: saved.finished_at_ms,
        elevated: false,
      });
    },
    getSavedScansSize() {
      enter('get_saved_scans_size');
      const files = [...savedScans.values()];
      return Promise.resolve({
        files: files.length,
        bytes: files.reduce((sum, f) => sum + f.file_bytes, 0),
      });
    },
    deleteSavedScans() {
      enter('delete_saved_scans');
      guardBusy();
      const files = [...savedScans.values()];
      savedScans.clear();
      forgetSavedTrees();
      return Promise.resolve({
        files: files.length,
        bytes: files.reduce((sum, f) => sum + f.file_bytes, 0),
      });
    },
    getExpertMode() {
      enter('get_expert_mode');
      return Promise.resolve(expert);
    },
    setExpertMode(on) {
      enter('set_expert_mode', { on });
      if (on && !expert) {
        if (dialog === 'cancel') {
          throw new IpcError('Cancelled', 'no se confirmó el modo experto; sigue apagado');
        }
        expert = true;
      }
      if (!on) expert = false;
      return Promise.resolve(expert);
    },
    expertRecycle(scanId, nodeIds) {
      enter('expert_recycle', { scanId, nodeIds });
      if (nodeIds.length > 50) throw new IpcError('InvalidArgument', '«node_ids» supera los 50');
      if (!expert) throw new IpcError('Rejected', 'el modo experto está apagado');
      requireLive(scanId);
      if (nodeIds.length === 0) throw new IpcError('Rejected', 'no se eligió ningún elemento');
      const items = nodeIds.map((id) => {
        const node = byId.get(id);
        if (!node || id === 0) throw new IpcError('Rejected', `el nodo ${id} no se puede enviar`);
        if (node.protected) {
          throw new IpcError('Rejected', `el nodo ${id} es una zona protegida del sistema`);
        }
        // REQ-097: una ruta excluida en Ajustes nunca se envía.
        if (mockIsExcluded(node.path, settings.exclusions)) {
          throw new IpcError('Rejected', `«${node.path}» está en una ruta excluida en Ajustes`);
        }
        const kept = keptBelow(node);
        return {
          node_id: id,
          path: pathOf(id),
          size: node.size,
          kept: kept.bytes,
          keptEntries: kept.entries,
        };
      });
      guardBusy();
      guardDialog();
      return Promise.resolve(recycledReport(items));
    },
    findDuplicates(scanId, minSize) {
      enter('find_duplicates', { scanId, minSize });
      range('min_size', minSize, 64 * 1024, GIB);
      requireLive(scanId);
      const event: DuplicatesProgressEvent = {
        scan_id: scanId,
        phase: 'full',
        files_done: 5,
        files_total: 5,
        bytes_done: 2124 * MIB,
        bytes_total: 2124 * MIB,
      };
      duplicatesListeners.forEach((handler) => {
        handler(event);
      });
      const groups = duplicateGroups().filter((g) => g.size >= minSize);
      searchCounter += 1;
      lastSearch = {
        search_id: searchCounter,
        scan_id: scanId,
        min_size: minSize,
        groups,
        groups_dropped: 0,
        recoverable: groups.reduce((sum, g) => sum + g.recoverable, 0),
        skipped: { cloud: 2, system: 14, hardlinks: 1, reparse: 0, excluded: 0, unreadable: 0 },
        cancelled: false,
      };
      return Promise.resolve(structuredClone(lastSearch));
    },
    cancelDuplicates() {
      enter('cancel_duplicates');
      throw new IpcError('NotFound', 'no hay una búsqueda de duplicados en curso');
    },
    recycleDuplicates(scanId, searchId, selections) {
      enter('recycle_duplicates', { scanId, searchId, selections });
      requireLive(scanId);
      if (lastSearch === null || lastSearch.search_id !== searchId) {
        throw new IpcError('NotFound', 'esa búsqueda de duplicados ya no está disponible');
      }
      const search = lastSearch;
      const total = selections.reduce((sum, s) => sum + s.copies.length, 0);
      if (total === 0) throw new IpcError('Rejected', 'no se eligió ninguna copia');
      if (total > 50) throw new IpcError('Rejected', 'como mucho 50 copias por orden');
      const items = selections.flatMap((s) => {
        const group = search.groups[s.group];
        if (!group) throw new IpcError('Rejected', `el grupo ${s.group} no está en la búsqueda`);
        if (new Set(s.copies).size >= group.copies.length) {
          throw new IpcError('Rejected', `en el grupo ${s.group} debe quedar al menos una copia`);
        }
        return s.copies.map((c) => {
          const copy = group.copies[c];
          if (!copy) throw new IpcError('Rejected', `la copia ${c} no está en el grupo`);
          if (copy.tier === 'user_data' && !expert) {
            throw new IpcError('Rejected', 'son datos personales: necesita el modo experto');
          }
          return { node_id: copy.node_id, path: copy.path, size: copy.on_disk };
        });
      });
      guardBusy();
      guardDialog();
      return Promise.resolve(recycledReport(items));
    },
    onCleanupProgress(handler) {
      cleanupListeners.add(handler);
      return Promise.resolve(() => {
        cleanupListeners.delete(handler);
      });
    },
    onCleanupOutput(handler) {
      outputListeners.add(handler);
      return Promise.resolve(() => {
        outputListeners.delete(handler);
      });
    },
    onDuplicatesProgress(handler) {
      duplicatesListeners.add(handler);
      return Promise.resolve(() => {
        duplicatesListeners.delete(handler);
      });
    },
    getCloudStorage() {
      enter('get_cloud_storage');
      return Promise.resolve(structuredClone(cloudStorage));
    },
    getFreeUp(scanId) {
      enter('get_free_up', { scanId });
      requireLive(scanId);
      const groups = freeUpGroups.map((g) => ({ ...g }));
      const dto: FreeUpDto = {
        scan_id: scanId,
        groups,
        total_bytes: groups.reduce((sum, g) => sum + g.bytes, 0),
        total_files: groups.reduce((sum, g) => sum + g.files, 0),
        truncated: false,
      };
      return Promise.resolve(dto);
    },
    runFreeUp(scanId, groupIds) {
      enter('run_free_up', { scanId, groupIds });
      requireLive(scanId);
      if (groupIds.length === 0) throw new IpcError('InvalidArgument', 'no hay carpetas elegidas');
      const chosen = freeUpGroups.filter((g) => groupIds.includes(g.id));
      if (chosen.length !== new Set(groupIds).size) {
        throw new IpcError('InvalidArgument', 'una carpeta no está en la lista');
      }
      guardBusy();
      guardDialog();
      const bytes = chosen.reduce((sum, g) => sum + g.bytes, 0);
      const report: FreeUpReportDto = {
        requested: chosen.reduce((sum, g) => sum + g.files, 0),
        requested_bytes: bytes,
        freed_bytes: bytes,
        pending: 0,
        skipped: 0,
        failed: 0,
      };
      freeUpGroups = freeUpGroups.filter((g) => !groupIds.includes(g.id));
      return Promise.resolve(report);
    },
    getStaleTasks() {
      enter('get_stale_tasks');
      return Promise.resolve({ count: portable ? staleTasks : 0 });
    },
    onScanProgress(handler) {
      progressListeners.add(handler);
      return Promise.resolve(() => {
        progressListeners.delete(handler);
      });
    },
    onScanFinished(handler) {
      finishedListeners.add(handler);
      return Promise.resolve(() => {
        finishedListeners.delete(handler);
      });
    },
    onScanSaved(handler) {
      savedListeners.add(handler);
      return Promise.resolve(() => {
        savedListeners.delete(handler);
      });
    },
    onRecommendationsChanged(handler) {
      recommendationsListeners.add(handler);
      return Promise.resolve(() => {
        recommendationsListeners.delete(handler);
      });
    },
    getAppearance() {
      enter('get_appearance');
      return Promise.resolve(appearance());
    },
    onAppearanceChanged(handler) {
      appearanceListeners.add(handler);
      return Promise.resolve(() => {
        appearanceListeners.delete(handler);
      });
    },
    getAbout() {
      enter('get_about');
      return Promise.resolve({
        version: '0.5.0',
        install: portable ? 'portable' : 'installed',
        windows_build: 26200,
        arch: 'x86_64',
      });
    },
    openLink(link) {
      enter('open_link', { link });
      return Promise.resolve();
    },
    getCrashReports() {
      enter('get_crash_reports');
      return Promise.resolve(crashReports());
    },
    answerCrashReports(answer, ids) {
      enter('answer_crash_reports', { answer, ids });
      if (answer !== 'once') settings = { ...settings, crash_reports: answer };
      crashes = answer === 'never' ? [] : crashes.filter((c) => !ids.includes(c.id));
      return Promise.resolve(tellCrashes());
    },
    setCrashPermission(permission) {
      enter('set_crash_permission', { permission });
      settings = { ...settings, crash_reports: permission };
      if (permission === 'never') crashes = [];
      return Promise.resolve(tellCrashes());
    },
    recordUiCrash(kind) {
      enter('record_ui_crash', { kind });
      addCrash('ui');
      return Promise.resolve();
    },
    onCrashPending(handler) {
      crashListeners.add(handler);
      return Promise.resolve(() => {
        crashListeners.delete(handler);
      });
    },
    onUpdateProgress(handler) {
      updateListeners.add(handler);
      return Promise.resolve(() => {
        updateListeners.delete(handler);
      });
    },
  };

  // A throw inside a method must reject, like a failed `invoke`, never throw synchronously.
  const api = Object.fromEntries(
    Object.entries(raw).map(([name, fn]) => [
      name,
      async (...args: unknown[]) => (fn as (...a: unknown[]) => unknown)(...args),
    ]),
  ) as unknown as IpcApi;

  const controls: MockControls = {
    failNext(command, code, message = 'fallo simulado') {
      failOnce.set(command, new IpcError(code, message));
    },
    failAlways(command, code, message = 'fallo simulado') {
      failEvery.set(command, new IpcError(code, message));
    },
    clearFailures() {
      failOnce.clear();
      failEvery.clear();
    },
    setBusy(value) {
      busy = value;
    },
    setElevationAvailable(available) {
      elevationOn = available;
    },
    setDialogAnswer(answer) {
      dialog = answer;
    },
    setPickedFolder(folder) {
      nextPickedFolder = folder;
    },
    setAppearance(next) {
      if (next.accent !== undefined) windowsAccent = next.accent;
      if (next.blocked !== undefined) materialBlocked = next.blocked;
      tellAppearance();
    },
    setCrashSaved(value) {
      crashSaved = value;
    },
    setCrashAvailable(value) {
      crashAvailable = value;
    },
    crash: addCrash,
    setPortable(value) {
      portable = value;
    },
    setPortableScheduling(value) {
      portableScheduling = value;
    },
    setPortablePackage(value) {
      portablePackage = value;
    },
    setStaleTasks(count) {
      staleTasks = count;
    },
    setDrives(next) {
      drives = next === null ? null : next.map((d) => ({ ...d }));
    },
    setCloudStorage(storage) {
      cloudStorage = structuredClone(storage);
    },
    setFreeUp(groups) {
      freeUpGroups = groups.map((g) => ({ ...g }));
    },
    setAvailableUpdate(version) {
      availableUpdate = version;
    },
    setScheduledResult(taskId, result) {
      if (result) taskResults.set(taskId, result);
      else taskResults.delete(taskId);
    },
    setSavedScan(letter, finishedAtMs) {
      if (finishedAtMs === null) savedScans.delete(letter);
      else savedScans.set(letter, savedScan(letter, finishedAtMs));
    },
    failNextSave(error) {
      nextSaveError = error;
    },
    emitProgress,
    finishScan,
    calls: () => calls,
    expertMode: () => expert,
  };

  return { api, controls };
}
