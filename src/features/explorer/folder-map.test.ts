import { afterEach, describe, expect, it } from 'vitest';

import type { ExplorerView, IpcApi, NodeView } from '../../ipc/types';
import { buildFolderMap, folderMapApi, loadFolderMap, saveFolderMap } from './folder-map';

const GIB = 1024 ** 3;

function node(
  id: number,
  name: string,
  kind: 'dir' | 'file',
  bytes: number,
  extra: Partial<NodeView> = {},
): NodeView {
  return {
    id,
    name,
    kind,
    category: 'other',
    logical: bytes,
    on_disk: bytes,
    protected: false,
    ...extra,
  };
}

const VIEW: ExplorerView = {
  version: 1,
  root: node(0, 'C:\\', 'dir', 100 * GIB, {
    children: [
      node(10, 'Users', 'dir', 60 * GIB, {
        category: 'personal',
        children: [
          node(11, 'yohan', 'dir', 50 * GIB, {
            children: [node(12, 'Videos', 'dir', 30 * GIB, { more: true })],
          }),
          node(13, 'secreto-nomina.xlsx', 'file', 5 * GIB),
        ],
        others: { count: 3, logical: GIB, on_disk: GIB },
      }),
      node(20, 'Windows', 'dir', 30 * GIB, { category: 'system', protected: true }),
      node(30, 'pagefile.sys', 'file', 8 * GIB),
    ],
  }),
};

afterEach(() => window.localStorage.clear());

describe('mapa de carpetas guardado', () => {
  it('guarda solo carpetas: los archivos pasan a «otros» sin su nombre', () => {
    const map = buildFolderMap(VIEW, 'c', 1_700_000_000_000);
    const json = JSON.stringify(map);
    expect(json).not.toContain('secreto-nomina');
    expect(json).not.toContain('pagefile');
    expect(map.letter).toBe('C');
    expect(map.root.o).toEqual([1, 8 * GIB, 8 * GIB]);
    const users = map.root.k?.[0];
    expect(users?.n).toBe('Users');
    expect(users?.o).toEqual([4, 6 * GIB, 6 * GIB]);
    expect(map.root.k?.[1]?.p).toBe(true);
  });

  it('se lee tal como se guardó, solo para su unidad', () => {
    const map = buildFolderMap(VIEW, 'C', 1);
    saveFolderMap(map);
    expect(loadFolderMap('c')).toEqual(map);
    expect(loadFolderMap('D')).toBeNull();
  });

  it('una entrada dañada o con otra forma cuenta como nada', () => {
    const key = 'spacewise.folderMap.C';
    const good = buildFolderMap(VIEW, 'C', 1);
    const cases: unknown[] = [
      'no es json',
      { ...good, version: 2 },
      { ...good, letter: 'D' },
      { ...good, root: { ...good.root, c: 'malware' } },
      { ...good, root: { ...good.root, l: -1 } },
      { ...good, root: { ...good.root, k: [] } },
      { ...good, root: { ...good.root, o: [0, 0, 0] } },
    ];
    // Más profundo de lo que sirve el backend.
    let deep: Record<string, unknown> = { n: 'x', c: 'other', l: 1, d: 1 };
    for (let i = 0; i < 12; i += 1) deep = { n: 'x', c: 'other', l: 1, d: 1, k: [deep] };
    cases.push({ ...good, root: deep });
    for (const value of cases) {
      window.localStorage.setItem(key, typeof value === 'string' ? value : JSON.stringify(value));
      expect(loadFolderMap('C')).toBeNull();
    }
  });

  it('sirve a Explorar por ids en preorden, corta por profundidad y rechaza lo que pide memoria', async () => {
    const base = { listDrives: () => Promise.resolve([]) } as unknown as IpcApi;
    const api = folderMapApi(base, buildFolderMap(VIEW, 'C', 1));
    const top = await api.getNode(-1, 0, 1);
    expect(top.root.name).toBe('C:\\');
    expect(top.root.children?.map((c) => [c.id, c.name])).toEqual([
      [1, 'Users'],
      [4, 'Windows'],
    ]);
    expect(top.root.children?.[0]?.more).toBe(true);
    expect(top.root.children?.[0]?.children).toBeUndefined();
    expect(top.root.others).toEqual({ count: 1, logical: 8 * GIB, on_disk: 8 * GIB });
    const yohan = await api.getNode(-1, 2, 3);
    expect(yohan.root.name).toBe('yohan');
    expect(yohan.root.children?.[0]?.name).toBe('Videos');
    expect(yohan.root.children?.[0]?.more).toBeUndefined();
    await expect(api.getNode(-1, 99, 3)).rejects.toThrow();
    await expect(api.openInExplorer(-1, 1)).rejects.toThrow();
    await expect(api.getRecommendations(-1, 0, 10)).rejects.toThrow();
    await expect(api.listDrives()).resolves.toEqual([]);
  });
});
