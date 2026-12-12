import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider, type Language } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { IpcApi, OplogRecord } from '../../ipc/types';
import { groupHistory } from './history-model';
import { HistoryScreen } from './HistoryScreen';

const GIB = 1024 ** 3;

function record(fields: Record<string, unknown>): OplogRecord {
  return {
    time: '2026-12-02T10:00:00Z',
    rule: 'cache-npm',
    path: 'C:\\Users\\user\\npm\\a',
    size: GIB,
    action: 'recycle',
    result: 'moved_to_recycle_bin',
    dry_run: false,
    ...fields,
  };
}

async function setup(items: OplogRecord[], language: Language = 'es') {
  const mock = createMockIpc();
  const api: IpcApi = {
    ...mock.api,
    getOplog: (offset) => Promise.resolve({ total: items.length, offset, items }),
  };
  const user = userEvent.setup();
  render(
    <I18nProvider initial={language}>
      <HistoryScreen api={api} scanId={null} />
    </I18nProvider>,
  );
  return { user, mock, api };
}

describe('groupHistory', () => {
  it('junta registros seguidos de la misma regla y acción, y separa los lejanos', () => {
    const entries = groupHistory(
      [
        record({ time: '2026-12-02T10:05:00Z' }),
        record({ time: '2026-12-02T10:00:00Z', size: 2 * GIB }),
        record({ time: '2026-12-01T10:00:00Z' }),
        record({ time: '2026-12-01T09:58:00Z', rule: 'temp-usuario' }),
      ],
      0,
    );
    expect(entries.map((e) => e.items.length)).toEqual([2, 1, 1]);
    expect(entries[0]?.movedBytes).toBe(3 * GIB);
    expect(entries[0]?.drive).toBe('C');
  });

  it('no cuenta como espacio lo que se omitió o falló', () => {
    const [entry] = groupHistory(
      [
        record({}),
        record({ result: 'skipped:in_use', time: '2026-12-02T09:59:00Z' }),
        record({ result: 'failed', detail: 'win32=5', time: '2026-12-02T09:58:00Z' }),
      ],
      0,
    );
    expect(entry?.movedBytes).toBe(GIB);
    expect(entry?.kind).toBe('partial');
  });
});

describe('HistoryScreen', () => {
  it('pinta la entrada legible: regla traducida, destino y estado, sin ids ni códigos crudos', async () => {
    await setup([record({}), record({ result: 'skipped:in_use', time: '2026-12-02T09:59:00Z' })]);
    const table = await screen.findByRole('table');
    const text = table.textContent ?? '';
    expect(text).toContain('Caché de npm');
    expect(text).toContain('A la Papelera');
    expect(text).toContain('2 elementos');
    expect(text).toContain('C:');
    expect(text).not.toMatch(/cache-npm|skipped|moved_to_recycle_bin|in_use/);
  });

  it('despliega los elementos con su ruta y el motivo traducido', async () => {
    const { user } = await setup([
      record({ path: 'C:\\Users\\user\\npm\\a' }),
      record({
        path: 'C:\\Users\\user\\npm\\b',
        result: 'skipped:in_use',
        time: '2026-12-02T09:59:00Z',
      }),
    ]);
    await user.click(await screen.findByRole('button', { name: /Ver elementos/ }));
    expect(screen.getByText('C:\\Users\\user\\npm\\a')).toBeTruthy();
    const skipped = screen.getByText(/Omitido \(otro programa lo estaba usando\)/);
    expect(skipped.textContent).toContain('otro programa lo estaba usando');
    expect(screen.getByText(/Ruta original|restaurar/i)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: /Ocultar elementos/ }));
    expect(screen.queryByText('C:\\Users\\user\\npm\\a')).toBeNull();
  });

  it('distingue Papelera, borrado para siempre y herramienta propia', async () => {
    await setup([
      record({
        rule: 'temp-usuario',
        action: 'permanent_delete',
        result: 'freed',
        time: '2026-12-03T10:00:00Z',
      }),
      record({
        rule: 'docker-prune',
        action: 'command',
        result: 'command_ran',
        path: '',
        time: '2026-12-02T10:00:00Z',
      }),
      record({ time: '2026-12-01T10:00:00Z' }),
    ]);
    const table = await screen.findByRole('table');
    const rows = within(table)
      .getAllByRole('row')
      .filter((r) => r.classList.contains('history-row'));
    expect(rows[0]?.textContent).toContain('Borrado para siempre');
    expect(rows[1]?.textContent).toContain('Por la propia herramienta');
    expect(rows[2]?.textContent).toContain('A la Papelera');
  });

  it('en inglés usa los textos de ese idioma', async () => {
    await setup([record({})], 'en');
    const table = await screen.findByRole('table');
    expect(table.textContent).toContain('npm cache');
    expect(table.textContent).toContain('To the Recycle Bin');
    expect(table.textContent).toContain('1 item');
  });

  it('sin registros, explica qué verá el usuario', async () => {
    await setup([]);
    expect(await screen.findByText('Todavía no has limpiado nada')).toBeTruthy();
    expect(screen.getByText(/aparecerá aquí con la fecha/)).toBeTruthy();
    expect(screen.queryByRole('table')).toBeNull();
  });

  it('si el registro no se puede leer, avisa', async () => {
    const mock = createMockIpc();
    const api: IpcApi = { ...mock.api, getOplog: () => Promise.reject(new Error('x')) };
    render(
      <I18nProvider initial="es">
        <HistoryScreen api={api} scanId={null} />
      </I18nProvider>,
    );
    expect(await screen.findByText('No se pudo leer el historial.')).toBeTruthy();
  });

  it('exportar llama a export_oplog sin argumentos y dice cuántas líneas', async () => {
    const { user, mock } = await setup([record({})]);
    await user.click(await screen.findByRole('button', { name: /Exportar registro/ }));
    expect(await screen.findByText(/Registro exportado: 25 líneas/)).toBeTruthy();
    expect(mock.controls.calls().find((c) => c.command === 'export_oplog')?.args).toEqual({});
  });
});
