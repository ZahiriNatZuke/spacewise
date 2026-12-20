import { describe, expect, it, vi } from 'vitest';

import { createMockIpc } from './mock';
import {
  IpcError,
  type FinishedEvent,
  type NodeView,
  type SavedEvent,
  type ScheduledInput,
} from './types';

async function scanned() {
  const mock = createMockIpc();
  const { scan_id } = await mock.api.startScan('C');
  await Promise.resolve();
  return { ...mock, scanId: scan_id };
}

async function codeOf(promise: Promise<unknown>): Promise<string> {
  const error: unknown = await promise.catch((e: unknown) => e);
  expect(error).toBeInstanceOf(IpcError);
  return (error as IpcError).code;
}

function depthOf(node: NodeView): number {
  return 1 + Math.max(0, ...(node.children ?? []).map(depthOf));
}

describe('mock data', () => {
  it('lists drives and is deterministic', async () => {
    const a = await createMockIpc().api.listDrives();
    const b = await createMockIpc().api.listDrives();
    expect(a).toEqual(b);
    expect(a.map((d) => d.class)).toEqual(['fixed', 'fixed', 'removable']);
  });

  it('serves a 4-level tree with 40 children per node, largest first', async () => {
    const { api, scanId } = await scanned();
    const view = await api.getNode(scanId, 0, 8);
    expect(depthOf(view.root)).toBe(5);
    const top = view.root.children?.[0];
    expect(top?.children).toHaveLength(40);
    const sizes = (top?.children ?? []).map((c) => c.logical);
    expect(sizes).toEqual([...sizes].sort((x, y) => y - x));
    const shallow = await api.getNode(scanId, 0);
    expect(depthOf(shallow.root)).toBe(4);
  });

  it('uses only the user name usuario in profile paths', async () => {
    const { api, scanId } = await scanned();
    const page = await api.getRecommendations(scanId, 0, 50);
    const paths = page.items.map((c) => c.path).filter((p) => p.startsWith('C:\\Users\\'));
    expect(paths.length).toBeGreaterThan(0);
    expect(paths.every((p) => p.startsWith('C:\\Users\\usuario\\'))).toBe(true);
  });

  it('marks cut subtrees with more', async () => {
    const { api, scanId } = await scanned();
    const view = await api.getNode(scanId, 0, 3);
    const level2 = (view.root.children ?? []).flatMap((c) => c.children ?? []);
    const level3 = level2.flatMap((c) => c.children ?? []);
    expect(level3.some((n) => n.more === true)).toBe(true);
  });

  it('offers recommendations of several risks and actionabilities', async () => {
    const { api, scanId } = await scanned();
    const page = await api.getRecommendations(scanId, 0, 50);
    expect(new Set(page.items.map((c) => c.risk))).toEqual(
      new Set(['seguro', 'revisar', 'peligroso']),
    );
    expect(new Set(page.items.map((c) => c.actionability.kind))).toEqual(
      new Set(['executable', 'guide', 'informative']),
    );
    expect(page.total).toBe(page.items.length);
  });

  it('pages the operations log', async () => {
    const { api } = createMockIpc();
    const first = await api.getOplog(null, 0, 3);
    expect(first.runs.map((r) => [r.day, r.records.length])).toEqual([
      [false, 5],
      [false, 5],
      [false, 5],
    ]);
    const rest = await api.getOplog('C', first.next ?? 0, 100);
    expect(rest.next).toBeUndefined();
    expect(rest.runs.every((r) => r.day)).toBe(true);
    expect(first.runs.length + rest.runs.length).toBe(rest.total);
    expect((await api.getOplog('D', 0, 100)).total).toBe(0);
  });
});

describe('mock scan flow and events', () => {
  it('finishes the scan and emits progress then finished', async () => {
    const mock = createMockIpc();
    const progress = vi.fn();
    const finished = vi.fn<(e: FinishedEvent) => void>();
    await mock.api.onScanProgress(progress);
    await mock.api.onScanFinished(finished);
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    await Promise.resolve();
    expect(progress).toHaveBeenCalled();
    expect(finished).toHaveBeenCalledWith({
      scan_id,
      outcome: 'completed',
      entries: expect.any(Number),
      files: expect.any(Number),
      elapsed_ms: expect.any(Number),
      finished_at_ms: expect.any(Number),
      elevated: false,
    });
  });

  it('emits saved after finished, with the save error only when the save failed', async () => {
    const mock = createMockIpc();
    const order: string[] = [];
    const saved = vi.fn<(e: SavedEvent) => void>(() => order.push('saved'));
    await mock.api.onScanFinished(() => order.push('finished'));
    await mock.api.onScanSaved(saved);
    const first = await mock.api.startScan('C');
    await Promise.resolve();
    await Promise.resolve();
    expect(order).toEqual(['finished', 'saved']);
    expect(saved).toHaveBeenLastCalledWith({ scan_id: first.scan_id });
    expect((await mock.api.listSavedScans()).map((s) => s.letter)).toEqual(['C']);

    mock.controls.failNextSave('disk_full');
    const second = await mock.api.startScan('C');
    await Promise.resolve();
    await Promise.resolve();
    expect(saved).toHaveBeenLastCalledWith({ scan_id: second.scan_id, save_error: 'disk_full' });
  });

  it('offers a permanent-delete candidate only when asked, with the new backend data', async () => {
    const plain = createMockIpc();
    const withPerm = createMockIpc({ permanentDeleteCandidate: true });
    const pageOf = async (m: typeof plain) => {
      const { scan_id } = await m.api.startScan('C');
      await Promise.resolve();
      await Promise.resolve();
      return m.api.getRecommendations(scan_id, 0, 50);
    };
    const base = await pageOf(plain);
    const extra = await pageOf(withPerm);
    expect(extra.items).toHaveLength(base.items.length + 1);
    const perm = extra.items.find(
      (c) =>
        c.risk === 'seguro' &&
        c.regenerates &&
        c.method === 'recycle' &&
        c.permanent_delete_allowed,
    );
    expect(perm?.category).toBe('cache');
    expect(base.items.every((c) => c.category !== undefined && c.desc_es !== undefined)).toBe(true);
    expect(base.protected_zones?.[0]?.name_es).toBe('Carpeta de Windows');
    const drives = await plain.api.listDrives();
    expect(drives[0]).toMatchObject({ label: 'Windows', filesystem: 'NTFS', media: 'nvme' });
  });

  it('with autoFinishScan off the scan is not readable until finishScan', async () => {
    const mock = createMockIpc({ autoFinishScan: false });
    const { scan_id } = await mock.api.startScan('C');
    expect(await codeOf(mock.api.getNode(scan_id, 0))).toBe('NoScan');
    mock.controls.emitProgress({ entries: 5 });
    mock.controls.finishScan('completed');
    await expect(mock.api.getNode(scan_id, 0)).resolves.toBeDefined();
  });

  it('unsubscribes', async () => {
    const mock = createMockIpc({ autoFinishScan: false });
    const handler = vi.fn();
    const off = await mock.api.onScanProgress(handler);
    off();
    mock.controls.emitProgress();
    expect(handler).not.toHaveBeenCalled();
  });
});

describe('mock errors', () => {
  it('validates arguments and ids', async () => {
    const { api, scanId } = await scanned();
    expect(await codeOf(api.startScan('1'))).toBe('InvalidArgument');
    expect(await codeOf(api.startScan('Z'))).toBe('NotFound');
    expect(await codeOf(api.getNode(scanId, 0, 2))).toBe('InvalidArgument');
    expect(await codeOf(api.getNode(scanId + 1, 0))).toBe('NotFound');
    expect(await codeOf(api.getNode(scanId, 999999))).toBe('NotFound');
    expect(await codeOf(api.getRecommendations(scanId, 0, 0))).toBe('InvalidArgument');
  });

  it('forces Busy', async () => {
    const { api, controls } = await scanned();
    controls.setBusy(true);
    expect(await api.getCleanupBusy()).toBe(true);
    expect(await codeOf(api.startScan('C'))).toBe('Busy');
    expect(await codeOf(api.emptyRecycleBin('C'))).toBe('Busy');
    controls.setBusy(false);
    expect(await api.getCleanupBusy()).toBe(false);
  });

  it('forces any code once or always', async () => {
    const { api, controls } = createMockIpc();
    controls.failNext('list_drives', 'Failed', 'disco');
    expect(await codeOf(api.listDrives())).toBe('Failed');
    await expect(api.listDrives()).resolves.toHaveLength(3);
    controls.failAlways('list_drives', 'Internal');
    expect(await codeOf(api.listDrives())).toBe('Internal');
    expect(await codeOf(api.listDrives())).toBe('Internal');
    controls.clearFailures();
    await expect(api.listDrives()).resolves.toHaveLength(3);
  });

  it('answers Cancelled when the dialog is cancelled', async () => {
    const { api, controls, scanId } = await scanned();
    const plan = await api.buildPreview(scanId, [0]);
    controls.setDialogAnswer('cancel');
    expect(await codeOf(api.runCleanup(plan.plan_id, [0], []))).toBe('Cancelled');
    expect(await codeOf(api.emptyRecycleBin('C'))).toBe('Cancelled');
    expect(await api.exportOplog()).toEqual({ exported: false, lines: 0 });
  });

  it('records the calls', async () => {
    const { api, controls } = createMockIpc();
    await api.getSettings();
    expect(controls.calls()).toEqual([{ command: 'get_settings', args: {} }]);
  });
});

describe('mock cleanup flow', () => {
  it('previews, dry-runs and cleans only ids of the plan', async () => {
    const { api, scanId } = await scanned();
    const plan = await api.buildPreview(scanId, [0, 3]);
    expect(plan.items.map((i) => i.candidate_id)).toEqual([0, 3]);
    const dry = await api.dryRun(plan.plan_id);
    expect(dry.dry_run).toBe(true);
    expect(dry.items.every((i) => i.result === 'dry_run')).toBe(true);
    const done = await api.runCleanup(plan.plan_id, [0, 1], [1]);
    expect(done.freed_bytes).toBe(plan.items[1]?.size_on_disk);
    expect(done.moved_to_recycle_bin_bytes).toBe(plan.items[0]?.size_on_disk);
  });

  it('rejects what the plan does not allow', async () => {
    const { api, scanId } = await scanned();
    expect(await codeOf(api.buildPreview(scanId, [4]))).toBe('Rejected');
    expect(await codeOf(api.buildPreview(scanId, [5]))).toBe('Rejected');
    expect(await codeOf(api.buildPreview(scanId, [99]))).toBe('NotFound');
    expect(await codeOf(api.buildPreview(scanId, []))).toBe('InvalidArgument');
    expect(await codeOf(api.dryRun('plan-inventado'))).toBe('Rejected');
    const plan = await api.buildPreview(scanId, [0, 3]);
    expect(await codeOf(api.runCleanup(plan.plan_id, [0], []))).toBe('Rejected');
    expect(await codeOf(api.runCleanup(plan.plan_id, [0, 1], [0]))).toBe('Rejected');
  });

  it('confirms an unknown tool only when the plan asks for it', async () => {
    const { api, scanId } = await scanned();
    const plan = await api.buildPreview(scanId, [0, 2]);
    expect(await codeOf(api.confirmUnknownTool(plan.plan_id, 0))).toBe('Rejected');
    await expect(api.confirmUnknownTool(plan.plan_id, 1)).resolves.toBeUndefined();
  });
});

describe('mock settings', () => {
  it('stores what it is given, but a marker folder only from the folder picker', async () => {
    const { api, controls } = createMockIpc();
    const wanted = {
      version: 3,
      markers: { Projects: 'D:\\Dev' },
      updates_enabled: true,
      language: 'en' as const,
      theme: 'system' as const,
      accent: 'spacewise' as const,
      crash_reports: 'ask' as const,
      material: 'solid' as const,
      exclusions: [],
      welcome_seen: true,
    };
    // The page cannot bring a folder of its own.
    expect(await codeOf(api.setSettings(wanted))).toBe('InvalidArgument');
    controls.setPickedFolder('D:\\Dev');
    await api.pickMarkerFolder('Projects');
    const dto = await api.setSettings(wanted);
    expect(dto.settings.markers).toEqual({ Projects: 'D:\\Dev' });
    expect(dto.settings.language).toBe('en');
    expect((await api.getSettings()).settings).toEqual(dto.settings);
    // Another folder is refused; removing the marker is allowed.
    expect(await codeOf(api.setSettings({ ...wanted, markers: { Projects: 'D:\\Other' } }))).toBe(
      'InvalidArgument',
    );
    expect((await api.setSettings({ ...wanted, markers: {} })).settings.markers).toEqual({});
  });

  it('starts with updates on', async () => {
    const { api } = createMockIpc();
    expect((await api.getSettings()).settings.updates_enabled).toBe(true);
  });
});

describe('mock updates', () => {
  const off = (api: ReturnType<typeof createMockIpc>['api']) =>
    api.setSettings({
      version: 3,
      markers: {},
      updates_enabled: false,
      language: 'es',
      theme: 'system',
      accent: 'spacewise',
      crash_reports: 'ask',
      material: 'solid',
      exclusions: [],
      welcome_seen: true,
    });

  it('reports a new version and installs only after the dialog says yes', async () => {
    const { api, controls } = createMockIpc();
    expect((await api.checkForUpdate()).status).toBe('up_to_date');
    controls.setAvailableUpdate('0.2.0');
    const info = await api.checkForUpdate();
    expect(info).toMatchObject({ status: 'available', version: '0.2.0', releases_url: null });
    controls.setDialogAnswer('cancel');
    await expect(api.installUpdate()).rejects.toMatchObject({ code: 'Cancelled' });
    controls.setDialogAnswer('accept');
    await api.installUpdate();
    expect((await api.checkForUpdate()).status).toBe('up_to_date');
  });

  it('with the switch off says disabled and refuses to install', async () => {
    const { api, controls } = createMockIpc();
    controls.setAvailableUpdate('0.2.0');
    await off(api);
    expect((await api.checkForUpdate()).status).toBe('disabled');
    await expect(api.installUpdate()).rejects.toMatchObject({ code: 'Rejected' });
  });

  it('the portable build only warns with the releases link', async () => {
    const { api, controls } = createMockIpc();
    controls.setPortable(true);
    controls.setAvailableUpdate('0.2.0');
    const info = await api.checkForUpdate();
    expect(info.portable).toBe(true);
    expect(info.releases_url).toBe('https://github.com/ZahiriNatZuke/spacewise/releases');
    await expect(api.installUpdate()).rejects.toMatchObject({ code: 'UnsupportedInPortable' });
  });

  it('rejects a settings object without a boolean switch', async () => {
    const { api } = createMockIpc();
    const bad = { version: 2, markers: {} } as unknown as Parameters<typeof api.setSettings>[0];
    await expect(api.setSettings(bad)).rejects.toMatchObject({ code: 'InvalidArgument' });
  });
});

describe('mock scheduled tasks', () => {
  const input: ScheduledInput = {
    drive: 'c',
    rules: ['temp-usuario'],
    schedule: { kind: 'daily', hour: 9, minute: 30 },
  };

  it('creates with the defaults of REQ-068, lists, updates and deletes', async () => {
    const { api } = createMockIpc();
    const created = await api.createScheduled(structuredClone(input));
    expect(created).toMatchObject({
      mode: 'scan_only',
      target: 'C:\\',
      brake: { enabled: true, factor: 3, min_bytes: 1024 ** 3, runs: 5 },
      schedule: { kind: 'daily', hour: 9, minute: 30 },
    });
    expect(await api.listScheduled()).toEqual([created]);
    expect(created.approval).toBeNull();
    const { scan_id } = await api.startScan('C');
    const page = await api.getRecommendations(scan_id, 0, 50);
    const ids = page.items.filter((c) => c.rule_id === 'temp-usuario').map((c) => c.id);
    const preview = await api.buildPreview(scan_id, ids);
    const clean: ScheduledInput = {
      drive: 'D',
      mode: 'clean',
      rules: ['temp-usuario'],
      schedule: { kind: 'weekly', days: ['monday', 'monday', 'friday'], hour: 22, minute: 0 },
    };
    // «Limpiar» needs the preview the user saw: it becomes the approved set of the task.
    expect(await codeOf(api.updateScheduled(created.id, clean))).toBe('InvalidArgument');
    expect(await codeOf(api.updateScheduled(created.id, { ...clean, plan_id: 'otra' }))).toBe(
      'Rejected',
    );
    const updated = await api.updateScheduled(created.id, { ...clean, plan_id: preview.plan_id });
    expect(updated).toMatchObject({ id: created.id, mode: 'clean', target: 'D:\\' });
    expect(updated.approval).toEqual({ items: ids.length, bytes: preview.total_bytes });
    expect(updated.preview_bytes).toEqual({ 'temp-usuario': preview.total_bytes });
    expect(updated.schedule).toEqual({
      kind: 'weekly',
      days: ['monday', 'friday'],
      hour: 22,
      minute: 0,
    });
    await api.deleteScheduled(created.id);
    expect(await api.listScheduled()).toEqual([]);
  });

  it('validates like the backend', async () => {
    const { api } = createMockIpc();
    const bad = [
      { ...input, drive: 'C:\\Windows' },
      { ...input, rules: ['windows-update'] },
      { ...input, rules: ['no-existe'] },
      { ...input, schedule: { kind: 'daily', hour: 24, minute: 0 } },
      { ...input, schedule: { kind: 'weekly', days: [], hour: 1, minute: 1 } },
      { ...input, preview_bytes: { 'cache-npm': 1 } },
      { ...input, brake: { enabled: true, factor: 0, min_bytes: 0, runs: 5 } },
    ] as ScheduledInput[];
    for (const wrong of bad) {
      expect(await codeOf(api.createScheduled(structuredClone(wrong)))).toBe('InvalidArgument');
    }
    expect(await api.listScheduled()).toEqual([]);
    expect(await codeOf(api.updateScheduled('no-existe', { ...input }))).toBe('NotFound');
    expect(await codeOf(api.deleteScheduled('no-existe'))).toBe('NotFound');
    expect(await codeOf(api.getScheduledResult('../x'))).toBe('InvalidArgument');
  });

  it('returns the result the test sets and null before the first run', async () => {
    const { api, controls } = createMockIpc();
    const { id } = await api.createScheduled({ ...input });
    expect(await api.getScheduledResult(id)).toBeNull();
    const result = {
      task_id: id,
      started_utc: '2026-12-02T10:00:00Z',
      mode: 'scan_only',
      outcome: 'scanned',
      reason: null,
      found_bytes: 5,
      moved_to_recycle_bin_bytes: 0,
      items_total: 1,
      items_done: 0,
      items_skipped: 0,
      rules: [{ rule_id: 'temp-usuario', bytes: 5 }],
      braked: [],
      warnings: [],
      log_ref: null,
      lock_was_abandoned: false,
    } as const;
    controls.setScheduledResult(id, structuredClone(result) as never);
    expect(await api.getScheduledResult(id)).toEqual({ ...result, seen: false });
  });

  it('answers UnsupportedInPortable in portable mode', async () => {
    const { api, controls } = createMockIpc();
    controls.setPortable(true);
    expect(await codeOf(api.listScheduled())).toBe('UnsupportedInPortable');
    expect(await codeOf(api.createScheduled({ ...input }))).toBe('UnsupportedInPortable');
    controls.setPortable(false);
    await expect(api.listScheduled()).resolves.toEqual([]);
  });

  it('opens a Settings page only for a candidate whose rule has one', async () => {
    const { api, scanId } = await scanned();
    const page = await api.getRecommendations(scanId, 0, 50);
    const withAction = page.items.find((c) => c.has_settings_action);
    expect(withAction).toBeDefined();
    await expect(api.openSettings(withAction?.id ?? -1)).resolves.toBeUndefined();
    const without = page.items.find((c) => !c.has_settings_action);
    expect(await codeOf(api.openSettings(without?.id ?? -1))).toBe('Rejected');
    expect(await codeOf(api.openSettings(999))).toBe('NotFound');
    expect(page.items.every((c) => c.loss_es !== undefined && c.loss_en !== undefined)).toBe(true);
  });

  it('shows a node of the scan in Explorer and refuses an unknown one', async () => {
    const { api, scanId } = await scanned();
    await expect(api.openInExplorer(scanId, 0)).resolves.toBeUndefined();
    expect(await codeOf(api.openInExplorer(scanId, 987654))).toBe('NotFound');
  });

  it('opens the releases page only in portable mode and exposes the mode in settings', async () => {
    const { api, controls } = createMockIpc();
    expect(await codeOf(api.openReleasesPage())).toBe('Rejected');
    expect(await api.getSettings()).toMatchObject({ portable: false, keeps_scheduled: false });
    controls.setPortable(true);
    await expect(api.openReleasesPage()).resolves.toBeUndefined();
    expect(await api.getSettings()).toMatchObject({ portable: true, keeps_scheduled: true });
  });

  it('marks the last result as seen until a newer run replaces it', async () => {
    const { api, controls } = createMockIpc();
    const { id } = await api.createScheduled({ ...input });
    expect(await codeOf(api.markScheduledResultSeen(id))).toBe('NotFound');
    const run = (started: string) => ({
      task_id: id,
      started_utc: started,
      mode: 'scan_only',
      outcome: 'scanned',
      reason: null,
      found_bytes: 5,
      moved_to_recycle_bin_bytes: 0,
      items_total: 1,
      items_done: 0,
      items_skipped: 0,
      rules: [],
      braked: [],
      warnings: [],
      log_ref: null,
      lock_was_abandoned: false,
    });
    controls.setScheduledResult(id, run('2026-12-02T10:00:00Z') as never);
    expect((await api.getScheduledResult(id))?.seen).toBe(false);
    await api.markScheduledResultSeen(id);
    expect((await api.getScheduledResult(id))?.seen).toBe(true);
    controls.setScheduledResult(id, run('2026-12-03T10:00:00Z') as never);
    expect((await api.getScheduledResult(id))?.seen).toBe(false);
    controls.setPortable(true);
    expect(await codeOf(api.markScheduledResultSeen(id))).toBe('UnsupportedInPortable');
  });

  it('reports the next run of a task as local time in the future', async () => {
    const { api } = createMockIpc();
    const task = await api.createScheduled({ ...input });
    expect(task.next_run).toMatch(/^\d{4}-\d{2}-\d{2}T09:30:00$/);
    expect(new Date(task.next_run ?? '').getTime()).toBeGreaterThan(Date.now());
  });
});

describe('mock: un escaneo guardado es de solo lectura (REQ-084)', () => {
  it('el modo experto, los duplicados, «Liberar espacio» y las reglas de administrador lo rechazan', async () => {
    const mock = createMockIpc({ savedScans: ['D'], elevatedCandidates: true });
    await mock.api.setExpertMode(true);
    const { scan_id } = await mock.api.loadSavedScan('D');
    expect(await codeOf(mock.api.expertRecycle(scan_id, [1]))).toBe('Rejected');
    expect(await codeOf(mock.api.findDuplicates(scan_id, 64 * 1024))).toBe('Rejected');
    expect(await codeOf(mock.api.recycleDuplicates(scan_id, 1, [{ group: 0, copies: [0] }]))).toBe(
      'Rejected',
    );
    expect(await codeOf(mock.api.getFreeUp(scan_id))).toBe('Rejected');
    expect(await codeOf(mock.api.runFreeUp(scan_id, [0]))).toBe('Rejected');
    expect(await codeOf(mock.api.runElevatedRules(scan_id, [7]))).toBe('Rejected');
  });
});

describe('mock: el modo experto no envía rutas excluidas (REQ-097)', () => {
  it('rechaza un nodo excluido en Ajustes', async () => {
    const { api, scanId } = await scanned();
    await api.setExpertMode(true);
    const root = (await api.getNode(scanId, 0)).root;
    const child = root.children?.find((c) => c.kind === 'dir' && !c.protected);
    expect(child).toBeDefined();
    const current = (await api.getSettings()).settings;
    await api.setSettings({ ...current, exclusions: [`C:\\${child!.name}`] });
    expect((await api.getNode(scanId, child!.id)).root.excluded).toBe(true);
    expect(await codeOf(api.expertRecycle(scanId, [child!.id]))).toBe('Rejected');
  });
  it('con una subcarpeta excluida dentro, cuenta solo lo enviado y dice lo que se quedó', async () => {
    const { api, scanId } = await scanned();
    await api.setExpertMode(true);
    const root = (await api.getNode(scanId, 0)).root;
    const parent = root.children?.find(
      (c) => c.kind === 'dir' && !c.protected && !c.contains_system,
    );
    expect(parent).toBeDefined();
    const inside = (await api.getNode(scanId, parent!.id)).root.children?.find(
      (c) => c.kind === 'dir' && !c.protected,
    );
    expect(inside).toBeDefined();
    const current = (await api.getSettings()).settings;
    await api.setSettings({
      ...current,
      exclusions: [`C:\\${parent!.name}\\${inside!.name}`],
    });
    const report = await api.expertRecycle(scanId, [parent!.id]);
    expect(report.items[0]?.result).toBe('contents_moved_to_recycle_bin');
    const item = report.items[0]!;
    expect(report.kept_bytes).toBeGreaterThan(0);
    expect(item.kept_bytes).toBe(report.kept_bytes);
    expect(report.moved_to_recycle_bin_bytes + report.kept_bytes).toBe(item.size_on_disk);
  });
});
