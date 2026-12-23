import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import {
  APPEARANCE_EVENT,
  CLEANUP_OUTPUT_EVENT,
  CLEANUP_PROGRESS_EVENT,
  CRASH_EVENT,
  UPDATE_PROGRESS_EVENT,
  DUPLICATES_PROGRESS_EVENT,
  ERROR_CODES,
  FINISHED_EVENT,
  IpcError,
  PROGRESS_EVENT,
  RECOMMENDATIONS_EVENT,
  SAVED_EVENT,
  type AppearanceDto,
  type CleanupOutputEvent,
  type CleanupProgressEvent,
  type CrashReportsDto,
  type UpdateProgressEvent,
  type DuplicatesProgressEvent,
  type ErrorCode,
  type FinishedEvent,
  type IpcApi,
  type ProgressEvent,
  type RecommendationsChangedEvent,
  type SavedEvent,
} from './types';

/** Command names, in step with `COMMAND_NAMES` in src-tauri/src/ipc/commands.rs. */
export const COMMANDS = [
  'list_drives',
  'start_scan',
  'start_cloud_scan',
  'cancel_scan',
  'get_node',
  'get_recommendations',
  'get_cleaned_since',
  'list_saved_scans',
  'load_saved_scan',
  'get_saved_scans_size',
  'delete_saved_scans',
  'get_settings',
  'set_settings',
  'pick_marker_folder',
  'delete_local_data',
  'build_preview',
  'get_plan_files',
  'dry_run',
  'run_cleanup',
  'cancel_cleanup',
  'confirm_unknown_tool',
  'list_approved_tools',
  'revoke_approved_tool',
  'get_recycle_bin',
  'empty_recycle_bin',
  'get_oplog',
  'export_oplog',
  'get_cleanup_busy',
  'open_settings',
  'open_releases_page',
  'open_recycle_bin',
  'open_cloud_storage',
  'open_in_explorer',
  'app_ready',
  'get_cloud_storage',
  'get_free_up',
  'run_free_up',
  'get_stale_tasks',
  'list_scheduled',
  'create_scheduled',
  'update_scheduled',
  'delete_scheduled',
  'get_scheduled_result',
  'mark_scheduled_result_seen',
  'check_for_update',
  'install_update',
  'get_scan_history',
  'get_expert_mode',
  'set_expert_mode',
  'expert_recycle',
  'find_duplicates',
  'cancel_duplicates',
  'recycle_duplicates',
  'elevation_available',
  'elevation_status',
  'run_elevated_rules',
  'start_scan_elevated',
  'get_appearance',
  'get_about',
  'open_link',
  'get_crash_reports',
  'answer_crash_reports',
  'set_crash_permission',
  'record_ui_crash',
] as const;

export type CommandName = (typeof COMMANDS)[number];

function isErrorCode(value: unknown): value is ErrorCode {
  return typeof value === 'string' && (ERROR_CODES as readonly string[]).includes(value);
}

/** Turns whatever a rejected `invoke` carries into an `IpcError`. */
export function toIpcError(raw: unknown): IpcError {
  if (raw instanceof IpcError) return raw;
  if (typeof raw === 'object' && raw !== null) {
    const { code, message } = raw as { code?: unknown; message?: unknown };
    if (isErrorCode(code) && typeof message === 'string') return new IpcError(code, message);
  }
  // Not the backend's shape (transport failure, plugin error): never echo it to the UI.
  return new IpcError('Internal', 'fallo interno inesperado');
}

async function call<T>(command: CommandName, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw toIpcError(error);
  }
}

export function createClient(): IpcApi {
  return {
    listDrives: () => call('list_drives'),
    startScan: (letter) => call('start_scan', { letter }),
    startCloudScan: (letter) => call('start_cloud_scan', { letter }),
    startScanElevated: (letter) => call('start_scan_elevated', { letter }),
    elevationAvailable: () => call('elevation_available'),
    elevationStatus: () => call('elevation_status'),
    runElevatedRules: (scanId, candidateIds) =>
      call('run_elevated_rules', { scanId, candidateIds }),
    cancelScan: (scanId) => call('cancel_scan', { scanId }),
    getNode: (scanId, nodeId, depth, small) =>
      call(
        'get_node',
        small === true ? { scanId, nodeId, depth, small } : { scanId, nodeId, depth },
      ),
    getRecommendations: (scanId, offset, limit) =>
      call('get_recommendations', { scanId, offset, limit }),
    getSettings: () => call('get_settings'),
    setSettings: (settings) => call('set_settings', { settings }),
    pickMarkerFolder: (marker) => call('pick_marker_folder', { marker }),
    deleteLocalData: () => call('delete_local_data'),
    buildPreview: (scanId, candidateIds) => call('build_preview', { scanId, candidateIds }),
    getPlanFiles: (planId, itemId, query, offset, limit) =>
      call('get_plan_files', { planId, itemId, query, offset, limit }),
    dryRun: (planId) => call('dry_run', { planId }),
    runCleanup: (planId, candidateIds, permanentIds) =>
      call('run_cleanup', { planId, candidateIds, permanentIds }),
    cancelCleanup: () => call('cancel_cleanup'),
    confirmUnknownTool: (planId, toolId) => call('confirm_unknown_tool', { planId, toolId }),
    listApprovedTools: () => call('list_approved_tools'),
    revokeApprovedTool: (approvalId) => call('revoke_approved_tool', { approvalId }),
    getRecycleBin: (letter) => call('get_recycle_bin', { letter }),
    emptyRecycleBin: (letter) => call('empty_recycle_bin', { letter }),
    getOplog: (letter, offset, limit) => call('get_oplog', { letter, offset, limit }),
    exportOplog: () => call('export_oplog'),
    getCleanupBusy: () => call('get_cleanup_busy'),
    openSettings: (candidateId) => call('open_settings', { candidateId }),
    openReleasesPage: () => call('open_releases_page'),
    openRecycleBin: () => call('open_recycle_bin'),
    openCloudStorage: (letter) => call('open_cloud_storage', { letter }),
    openInExplorer: (scanId, nodeId) => call('open_in_explorer', { scanId, nodeId }),
    appReady: () => call('app_ready'),
    listScheduled: () => call('list_scheduled'),
    createScheduled: (input) => call('create_scheduled', { input }),
    updateScheduled: (taskId, input) => call('update_scheduled', { taskId, input }),
    deleteScheduled: (taskId) => call('delete_scheduled', { taskId }),
    getScheduledResult: (taskId) => call('get_scheduled_result', { taskId }),
    markScheduledResultSeen: (taskId) => call('mark_scheduled_result_seen', { taskId }),
    checkForUpdate: () => call('check_for_update'),
    installUpdate: () => call('install_update'),
    getCleanedSince: (scanId) => call('get_cleaned_since', { scanId }),
    listSavedScans: () => call('list_saved_scans'),
    loadSavedScan: (letter) => call('load_saved_scan', { letter }),
    getSavedScansSize: () => call('get_saved_scans_size'),
    deleteSavedScans: () => call('delete_saved_scans'),
    getScanHistory: () => call('get_scan_history'),
    getExpertMode: () => call('get_expert_mode'),
    setExpertMode: (on) => call('set_expert_mode', { on }),
    expertRecycle: (scanId, nodeIds) => call('expert_recycle', { scanId, nodeIds }),
    findDuplicates: (scanId, minSize) => call('find_duplicates', { scanId, minSize }),
    cancelDuplicates: () => call('cancel_duplicates'),
    recycleDuplicates: (scanId, searchId, selections) =>
      call('recycle_duplicates', { scanId, searchId, selections }),
    onCleanupProgress: (handler) =>
      listen<CleanupProgressEvent>(CLEANUP_PROGRESS_EVENT, (e) => {
        handler(e.payload);
      }),
    onCleanupOutput: (handler) =>
      listen<CleanupOutputEvent>(CLEANUP_OUTPUT_EVENT, (e) => {
        handler(e.payload);
      }),
    onDuplicatesProgress: (handler) =>
      listen<DuplicatesProgressEvent>(DUPLICATES_PROGRESS_EVENT, (e) => {
        handler(e.payload);
      }),
    getCloudStorage: () => call('get_cloud_storage'),
    getFreeUp: (scanId) => call('get_free_up', { scanId }),
    runFreeUp: (scanId, groupIds) => call('run_free_up', { scanId, groupIds }),
    getStaleTasks: () => call('get_stale_tasks'),
    onScanProgress: (handler) =>
      listen<ProgressEvent>(PROGRESS_EVENT, (e) => {
        handler(e.payload);
      }),
    onScanFinished: (handler) =>
      listen<FinishedEvent>(FINISHED_EVENT, (e) => {
        handler(e.payload);
      }),
    onScanSaved: (handler) =>
      listen<SavedEvent>(SAVED_EVENT, (e) => {
        handler(e.payload);
      }),
    onRecommendationsChanged: (handler) =>
      listen<RecommendationsChangedEvent>(RECOMMENDATIONS_EVENT, (e) => {
        handler(e.payload);
      }),
    getAppearance: () => call('get_appearance'),
    onAppearanceChanged: (handler) =>
      listen<AppearanceDto>(APPEARANCE_EVENT, (e) => {
        handler(e.payload);
      }),
    getAbout: () => call('get_about'),
    openLink: (link) => call('open_link', { link }),
    getCrashReports: () => call('get_crash_reports'),
    answerCrashReports: (answer, ids) => call('answer_crash_reports', { answer, ids }),
    setCrashPermission: (permission) => call('set_crash_permission', { permission }),
    recordUiCrash: (kind) => call('record_ui_crash', { kind }),
    onCrashPending: (handler) =>
      listen<CrashReportsDto>(CRASH_EVENT, (e) => {
        handler(e.payload);
      }),
    onUpdateProgress: (handler) =>
      listen<UpdateProgressEvent>(UPDATE_PROGRESS_EVENT, (e) => {
        handler(e.payload);
      }),
  };
}

export const ipc: IpcApi = createClient();
