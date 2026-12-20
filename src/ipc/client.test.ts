import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.hoisted(() => vi.fn());
const listen = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@tauri-apps/api/event', () => ({ listen }));

import commandsRs from '../../src-tauri/src/ipc/commands.rs?raw';
import manualRs from '../../src-tauri/src/ipc/manual.rs?raw';
import scanRs from '../../src-tauri/src/ipc/scan.rs?raw';
import { COMMANDS, createClient, toIpcError } from './client';
import { createMockIpc } from './mock';
import {
  DUPLICATES_PROGRESS_EVENT,
  FINISHED_EVENT,
  RECOMMENDATIONS_EVENT,
  SAVED_EVENT,
  IpcError,
  PROGRESS_EVENT,
  type IpcApi,
  type ScheduledInput,
} from './types';

const SCHEDULED_INPUT: ScheduledInput = {
  drive: 'C',
  rules: ['temp-usuario'],
  schedule: { kind: 'weekly', days: ['monday', 'friday'], hour: 9, minute: 30 },
};

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue(undefined);
  listen.mockReset();
});

describe('command names', () => {
  it('match COMMAND_NAMES in commands.rs, in the same order', () => {
    const block = /COMMAND_NAMES: &\[&str\] = &\[([^\]]*)\]/.exec(commandsRs);
    expect(block).not.toBeNull();
    // `splash_painted` is called only by `splash-boot.ts` (raw invoke, no client method).
    const names = [...(block?.[1] ?? '').matchAll(/"([a-z_]+)"/g)]
      .map((m) => m[1])
      .filter((n) => n !== 'splash_painted');
    expect(commandsRs).toContain('"splash_painted"');
    expect(names).toHaveLength(64);
    expect([...COMMANDS]).toEqual(names);
  });
});

describe('client calls invoke with the exact name and arguments', () => {
  const cases: [string, (c: IpcApi) => Promise<unknown>, string, unknown][] = [
    ['listDrives', (c) => c.listDrives(), 'list_drives', undefined],
    ['startScan', (c) => c.startScan('C'), 'start_scan', { letter: 'C' }],
    ['startCloudScan', (c) => c.startCloudScan('G'), 'start_cloud_scan', { letter: 'G' }],
    ['startScanElevated', (c) => c.startScanElevated('C'), 'start_scan_elevated', { letter: 'C' }],
    ['elevationAvailable', (c) => c.elevationAvailable(), 'elevation_available', undefined],
    ['elevationStatus', (c) => c.elevationStatus(), 'elevation_status', undefined],
    [
      'runElevatedRules',
      (c) => c.runElevatedRules(7, [1, 2]),
      'run_elevated_rules',
      { scanId: 7, candidateIds: [1, 2] },
    ],
    ['cancelScan', (c) => c.cancelScan(7), 'cancel_scan', { scanId: 7 }],
    ['getNode', (c) => c.getNode(7, 3, 4), 'get_node', { scanId: 7, nodeId: 3, depth: 4 }],
    [
      'getRecommendations',
      (c) => c.getRecommendations(7, 0, 50),
      'get_recommendations',
      { scanId: 7, offset: 0, limit: 50 },
    ],
    ['getCleanedSince', (c) => c.getCleanedSince(7), 'get_cleaned_since', { scanId: 7 }],
    ['listSavedScans', (c) => c.listSavedScans(), 'list_saved_scans', undefined],
    ['loadSavedScan', (c) => c.loadSavedScan('D'), 'load_saved_scan', { letter: 'D' }],
    ['getSavedScansSize', (c) => c.getSavedScansSize(), 'get_saved_scans_size', undefined],
    ['deleteSavedScans', (c) => c.deleteSavedScans(), 'delete_saved_scans', undefined],
    ['getSettings', (c) => c.getSettings(), 'get_settings', undefined],
    [
      'pickMarkerFolder',
      (c) => c.pickMarkerFolder('Projects'),
      'pick_marker_folder',
      { marker: 'Projects' },
    ],
    [
      'setSettings',
      (c) =>
        c.setSettings({
          version: 3,
          markers: { Projects: 'D:\\Dev' },
          updates_enabled: true,
          language: 'es',
          theme: 'system',
          accent: 'spacewise',
          crash_reports: 'ask',
          material: 'solid',
          exclusions: [],
          welcome_seen: true,
        }),
      'set_settings',
      {
        settings: {
          version: 3,
          markers: { Projects: 'D:\\Dev' },
          updates_enabled: true,
          language: 'es',
          theme: 'system',
          accent: 'spacewise',
          crash_reports: 'ask',
          material: 'solid',
          exclusions: [],
          welcome_seen: true,
        },
      },
    ],
    ['getAppearance', (c) => c.getAppearance(), 'get_appearance', undefined],
    ['getAbout', (c) => c.getAbout(), 'get_about', undefined],
    ['openLink', (c) => c.openLink('bug'), 'open_link', { link: 'bug' }],
    ['getCrashReports', (c) => c.getCrashReports(), 'get_crash_reports', undefined],
    [
      'answerCrashReports',
      (c) => c.answerCrashReports('once', ['a']),
      'answer_crash_reports',
      { answer: 'once', ids: ['a'] },
    ],
    [
      'setCrashPermission',
      (c) => c.setCrashPermission('never'),
      'set_crash_permission',
      { permission: 'never' },
    ],
    ['recordUiCrash', (c) => c.recordUiCrash('render'), 'record_ui_crash', { kind: 'render' }],
    ['checkForUpdate', (c) => c.checkForUpdate(), 'check_for_update', undefined],
    ['installUpdate', (c) => c.installUpdate(), 'install_update', undefined],
    ['deleteLocalData', (c) => c.deleteLocalData(), 'delete_local_data', undefined],
    [
      'buildPreview',
      (c) => c.buildPreview(7, [0, 2]),
      'build_preview',
      { scanId: 7, candidateIds: [0, 2] },
    ],
    [
      'getPlanFiles',
      (c) => c.getPlanFiles('p', 1, 'x', 0, 100),
      'get_plan_files',
      { planId: 'p', itemId: 1, query: 'x', offset: 0, limit: 100 },
    ],
    ['dryRun', (c) => c.dryRun('plan-1'), 'dry_run', { planId: 'plan-1' }],
    [
      'runCleanup',
      (c) => c.runCleanup('plan-1', [0, 1], [1]),
      'run_cleanup',
      { planId: 'plan-1', candidateIds: [0, 1], permanentIds: [1] },
    ],
    ['cancelCleanup', (c) => c.cancelCleanup(), 'cancel_cleanup', undefined],
    [
      'confirmUnknownTool',
      (c) => c.confirmUnknownTool('plan-1', 1),
      'confirm_unknown_tool',
      { planId: 'plan-1', toolId: 1 },
    ],
    ['listApprovedTools', (c) => c.listApprovedTools(), 'list_approved_tools', undefined],
    [
      'revokeApprovedTool',
      (c) => c.revokeApprovedTool('aa'),
      'revoke_approved_tool',
      { approvalId: 'aa' },
    ],
    ['getRecycleBin', (c) => c.getRecycleBin('D'), 'get_recycle_bin', { letter: 'D' }],
    ['emptyRecycleBin', (c) => c.emptyRecycleBin('D'), 'empty_recycle_bin', { letter: 'D' }],
    ['getOplog', (c) => c.getOplog('C', 0, 20), 'get_oplog', { letter: 'C', offset: 0, limit: 20 }],
    ['exportOplog', (c) => c.exportOplog(), 'export_oplog', undefined],
    ['getScanHistory', (c) => c.getScanHistory(), 'get_scan_history', undefined],
    ['getCleanupBusy', (c) => c.getCleanupBusy(), 'get_cleanup_busy', undefined],
    ['openSettings', (c) => c.openSettings(4), 'open_settings', { candidateId: 4 }],
    ['openRecycleBin', (c) => c.openRecycleBin(), 'open_recycle_bin', undefined],
    ['openCloudStorage', (c) => c.openCloudStorage('G'), 'open_cloud_storage', { letter: 'G' }],
    ['openReleasesPage', (c) => c.openReleasesPage(), 'open_releases_page', undefined],
    ['openInExplorer', (c) => c.openInExplorer(3, 7), 'open_in_explorer', { scanId: 3, nodeId: 7 }],
    ['appReady', (c) => c.appReady(), 'app_ready', undefined],
    ['getCloudStorage', (c) => c.getCloudStorage(), 'get_cloud_storage', undefined],
    ['getFreeUp', (c) => c.getFreeUp(3), 'get_free_up', { scanId: 3 }],
    ['runFreeUp', (c) => c.runFreeUp(3, [0, 2]), 'run_free_up', { scanId: 3, groupIds: [0, 2] }],
    ['getStaleTasks', (c) => c.getStaleTasks(), 'get_stale_tasks', undefined],
    ['listScheduled', (c) => c.listScheduled(), 'list_scheduled', undefined],
    [
      'createScheduled',
      (c) => c.createScheduled(SCHEDULED_INPUT),
      'create_scheduled',
      { input: SCHEDULED_INPUT },
    ],
    [
      'updateScheduled',
      (c) => c.updateScheduled('tarea-1', SCHEDULED_INPUT),
      'update_scheduled',
      { taskId: 'tarea-1', input: SCHEDULED_INPUT },
    ],
    [
      'deleteScheduled',
      (c) => c.deleteScheduled('tarea-1'),
      'delete_scheduled',
      { taskId: 'tarea-1' },
    ],
    [
      'getScheduledResult',
      (c) => c.getScheduledResult('tarea-1'),
      'get_scheduled_result',
      { taskId: 'tarea-1' },
    ],
    [
      'markScheduledResultSeen',
      (c) => c.markScheduledResultSeen('tarea-1'),
      'mark_scheduled_result_seen',
      { taskId: 'tarea-1' },
    ],
    ['getExpertMode', (c) => c.getExpertMode(), 'get_expert_mode', undefined],
    ['setExpertMode', (c) => c.setExpertMode(true), 'set_expert_mode', { on: true }],
    [
      'expertRecycle',
      (c) => c.expertRecycle(7, [3, 4]),
      'expert_recycle',
      { scanId: 7, nodeIds: [3, 4] },
    ],
    [
      'findDuplicates',
      (c) => c.findDuplicates(7, 1048576),
      'find_duplicates',
      { scanId: 7, minSize: 1048576 },
    ],
    ['cancelDuplicates', (c) => c.cancelDuplicates(), 'cancel_duplicates', undefined],
    [
      'recycleDuplicates',
      (c) => c.recycleDuplicates(7, 2, [{ group: 0, copies: [1] }]),
      'recycle_duplicates',
      { scanId: 7, searchId: 2, selections: [{ group: 0, copies: [1] }] },
    ],
  ];

  it.each(cases)('%s', async (_name, run, command, args) => {
    await run(createClient());
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith(command, args);
  });

  it('covers every command', () => {
    expect(cases.map((c) => c[2]).sort()).toEqual([...COMMANDS].sort());
  });

  it('returns what invoke resolves', async () => {
    invoke.mockResolvedValue(true);
    await expect(createClient().getCleanupBusy()).resolves.toBe(true);
  });
});

describe('error conversion', () => {
  it('turns the backend payload into an IpcError with its code', async () => {
    invoke.mockRejectedValue({ code: 'Busy', message: 'hay otra operación' });
    const error: unknown = await createClient()
      .startScan('C')
      .catch((e: unknown) => e);
    expect(error).toBeInstanceOf(IpcError);
    expect(error).toMatchObject({ code: 'Busy', message: 'hay otra operación' });
  });

  it.each(['Rejected', 'Cancelled', 'NoScan', 'ReadOnly', 'UnsupportedInPortable'] as const)(
    'keeps %s',
    (code) => {
      expect(toIpcError({ code, message: 'x' }).code).toBe(code);
    },
  );

  it.each([['texto suelto'], [null], [{ code: 'Inventado', message: 'x' }], [{ code: 'Busy' }]])(
    'maps an unknown shape (%j) to Internal without echoing it',
    (raw) => {
      const error = toIpcError(raw);
      expect(error.code).toBe('Internal');
      expect(error.message).not.toContain('Inventado');
    },
  );
});

describe('events', () => {
  it('listens to the three scan events and passes the payload', async () => {
    const unlisten = vi.fn();
    listen.mockResolvedValue(unlisten);
    const client = createClient();
    const onProgress = vi.fn();
    const onFinished = vi.fn();
    const onSaved = vi.fn();
    expect(await client.onScanProgress(onProgress)).toBe(unlisten);
    await client.onScanFinished(onFinished);
    await client.onScanSaved(onSaved);
    expect(listen.mock.calls.map((c) => c[0] as string)).toEqual([
      PROGRESS_EVENT,
      FINISHED_EVENT,
      SAVED_EVENT,
    ]);
    const handler = listen.mock.calls[0]?.[1] as (e: { payload: unknown }) => void;
    handler({ payload: { scan_id: 1 } });
    expect(onProgress).toHaveBeenCalledWith({ scan_id: 1 });
    const saved = listen.mock.calls[2]?.[1] as (e: { payload: unknown }) => void;
    saved({ payload: { scan_id: 1, save_error: 'disk_full' } });
    expect(onSaved).toHaveBeenCalledWith({ scan_id: 1, save_error: 'disk_full' });
  });

  it('uses the names the backend emits', () => {
    expect(PROGRESS_EVENT).toBe('scan://progress');
    expect(FINISHED_EVENT).toBe('scan://finished');
    expect(SAVED_EVENT).toBe('scan://saved');
    expect(scanRs).toContain(`"${SAVED_EVENT}"`);
    expect(DUPLICATES_PROGRESS_EVENT).toBe('duplicates://progress');
    expect(manualRs).toContain(`"${DUPLICATES_PROGRESS_EVENT}"`);
  });

  it('listens to the recommendations recomputed after an exclusion change (REQ-097)', async () => {
    const unlisten = vi.fn();
    listen.mockResolvedValue(unlisten);
    const onChanged = vi.fn();
    expect(await createClient().onRecommendationsChanged(onChanged)).toBe(unlisten);
    expect(listen.mock.calls[0]?.[0]).toBe(RECOMMENDATIONS_EVENT);
    expect(RECOMMENDATIONS_EVENT).toBe('scan://recommendations');
    expect(scanRs).toContain(`"${RECOMMENDATIONS_EVENT}"`);
    const handler = listen.mock.calls[0]?.[1] as (e: { payload: unknown }) => void;
    handler({ payload: { scan_id: 3, ids: [1, null, 0] } });
    expect(onChanged).toHaveBeenCalledWith({ scan_id: 3, ids: [1, null, 0] });
  });

  it('listens to the progress of a duplicate search', async () => {
    const unlisten = vi.fn();
    listen.mockResolvedValue(unlisten);
    const onProgress = vi.fn();
    expect(await createClient().onDuplicatesProgress(onProgress)).toBe(unlisten);
    expect(listen.mock.calls[0]?.[0]).toBe(DUPLICATES_PROGRESS_EVENT);
    const handler = listen.mock.calls[0]?.[1] as (e: { payload: unknown }) => void;
    handler({ payload: { scan_id: 2 } });
    expect(onProgress).toHaveBeenCalledWith({ scan_id: 2 });
  });
});

describe('interface parity', () => {
  it('the mock exposes the same functions as the client', () => {
    expect(Object.keys(createMockIpc().api).sort()).toEqual(Object.keys(createClient()).sort());
  });
});
