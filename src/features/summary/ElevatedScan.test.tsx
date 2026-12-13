import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { AppProvider } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { DriveDto } from '../../ipc/types';
import { ElevatedScan } from './ElevatedScan';

const base: DriveDto = {
  letter: 'C',
  root: 'C:\\',
  class: 'fixed',
  recycle_bin: true,
  scannable: true,
  total_bytes: 64,
  free_bytes: 30,
  filesystem: 'NTFS',
};

function show(drive: DriveDto) {
  const { api } = createMockIpc();
  render(
    <I18nProvider initial="es">
      <AppProvider api={api}>
        <ElevatedScan drive={drive} onStart={vi.fn()} />
      </AppProvider>
    </I18nProvider>,
  );
}

const LINK = 'Análisis con permisos de administrador';

// REQ-094 y REQ-099: el análisis con permisos lee la MFT; una unidad de red no tiene y se recorre
// sin permisos.
describe('análisis con permisos de administrador', () => {
  it('se ofrece en una unidad NTFS local', async () => {
    show(base);
    expect(await screen.findByRole('button', { name: LINK })).toBeTruthy();
  });

  it('no se ofrece en una unidad de red', async () => {
    show({ ...base, letter: 'Z', class: 'network' });
    // Espera a que el ayudante conteste antes de comprobar que no hay enlace.
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.queryByRole('button', { name: LINK })).toBeNull();
  });
});
