// Totales por día en el Historial (0.2.0): cuánto se liberó cada día, sin contar simulaciones.
import { render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { IpcApi, OplogRecord } from '../../ipc/types';
import { groupByDay, groupHistory } from './history-model';
import { HistoryScreen } from './HistoryScreen';

const GIB = 1024 ** 3;

function record(fields: Record<string, unknown>): OplogRecord {
  return {
    time: '2026-12-02T15:00:00Z',
    rule: 'cache-npm',
    path: 'C:\\Users\\user\\npm\\a',
    size: GIB,
    action: 'recycle',
    result: 'moved_to_recycle_bin',
    dry_run: false,
    ...fields,
  };
}

const RECORDS = [
  record({ time: '2026-12-02T15:00:00Z' }),
  record({ time: '2026-12-02T14:00:00Z', rule: 'temp-usuario', size: 2 * GIB }),
  // Una simulación del mismo día no suma.
  record({ time: '2026-12-02T13:00:00Z', rule: 'chrome-cache', dry_run: true, result: 'dry_run' }),
  record({ time: '2026-11-28T15:00:00Z', size: 3 * GIB }),
];

describe('groupByDay', () => {
  it('junta por día local y suma lo liberado sin las simulaciones', () => {
    const days = groupByDay(groupHistory(RECORDS, 0));
    expect(days).toHaveLength(2);
    expect(days[0]?.entries).toHaveLength(3);
    expect(days[0]?.freedBytes).toBe(3 * GIB);
    expect(days[1]?.freedBytes).toBe(3 * GIB);
  });

  it('las entradas sin fecha van juntas', () => {
    const days = groupByDay(groupHistory([record({ time: 'no es una fecha' })], 0));
    expect(days.map((d) => d.key)).toEqual(['unknown']);
  });
});

describe('HistoryScreen por días', () => {
  it('cada día abre con su fecha y lo que se liberó', async () => {
    const mock = createMockIpc();
    const api: IpcApi = {
      ...mock.api,
      getOplog: (offset) => Promise.resolve({ total: RECORDS.length, offset, items: RECORDS }),
    };
    render(
      <I18nProvider initial="es">
        <HistoryScreen api={api} scanId={null} />
      </I18nProvider>,
    );
    const table = await screen.findByRole('table');
    const days = within(table)
      .getAllByRole('rowheader')
      .filter((h) => h.closest('tr')?.classList.contains('history-day'));
    expect(days).toHaveLength(2);
    expect(days[0]?.textContent).toMatch(/2 dic 2026.*Liberaste 3 GB/);
    expect(days[1]?.textContent).toMatch(/28 nov 2026.*Liberaste 3 GB/);
  });
});
