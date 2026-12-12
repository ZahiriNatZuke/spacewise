import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { AppProvider } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { CloudStorageDto, IpcApi, SyncRootDto } from '../../ipc/types';
import { rootsOnDrive } from './cloud-model';
import { CloudPanel } from './CloudPanel';

const GIB = 1024 ** 3;

const ONEDRIVE: SyncRootDto = {
  id: 0,
  provider: 'onedrive',
  name: 'OneDrive - Personal',
  path: 'C:\\Users\\usuario\\OneDrive',
  measured: true,
  local_bytes: 3 * GIB,
  online_only_bytes: 10 * GIB,
  pinned_bytes: GIB,
  files: 120,
  online_only_files: 80,
  can_free_up: true,
};

const DROPBOX: SyncRootDto = {
  ...ONEDRIVE,
  id: 1,
  provider: 'dropbox',
  name: 'Dropbox (Trabajo)',
  path: 'D:\\Dropbox',
  can_free_up: false,
};

const STORAGE: CloudStorageDto = {
  roots: [ONEDRIVE, DROPBOX],
  drivefs: { drive: 'C', content_cache_bytes: 2 * GIB, total_bytes: 3 * GIB, accounts: 1 },
};

function renderPanel(api: IpcApi, props: Parameters<typeof CloudPanel>[0]) {
  return render(
    <I18nProvider initial="es">
      <AppProvider api={api}>
        <CloudPanel {...props} />
      </AppProvider>
    </I18nProvider>,
  );
}

describe('carpetas de la nube por unidad', () => {
  it('solo las de la letra pedida, sin distinguir mayúsculas', () => {
    expect(rootsOnDrive(STORAGE.roots, 'c').map((r) => r.id)).toEqual([0]);
    expect(rootsOnDrive(STORAGE.roots, 'D').map((r) => r.id)).toEqual([1]);
    expect(rootsOnDrive(STORAGE.roots, 'E')).toEqual([]);
  });
});

// REQ-087: lo local, lo que está solo en la nube y lo marcado, por carpeta.
describe('panel de la nube', () => {
  it('muestra OneDrive con sus tamaños y la caché de Google Drive de la unidad', async () => {
    const { api, controls } = createMockIpc();
    controls.setCloudStorage(STORAGE);
    renderPanel(api, { letter: 'C', scanId: null });
    expect(await screen.findByText('OneDrive - Personal')).toBeTruthy();
    expect(screen.getByText('Solo en la nube')).toBeTruthy();
    expect(screen.getByText('Caché de Google Drive')).toBeTruthy();
    expect(screen.queryByText('Dropbox (Trabajo)')).toBeNull();
    // Sin análisis vivo no se ofrece liberar.
    const button = screen.getByRole('button', { name: 'Liberar espacio (sigue en la nube)' });
    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/Escanea esta unidad/)).toBeTruthy();
  });

  it('un proveedor que no libera a petición solo se mide', async () => {
    const { api, controls } = createMockIpc();
    controls.setCloudStorage(STORAGE);
    renderPanel(api, { letter: 'D', scanId: null });
    expect(await screen.findByText('Dropbox (Trabajo)')).toBeTruthy();
    expect(screen.getByText(/solo se mide/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Liberar espacio/ })).toBeNull();
  });

  it('sin nube en la unidad no pinta nada', async () => {
    const { api, controls } = createMockIpc();
    const { container } = renderPanel(api, { letter: 'E', scanId: null });
    await waitFor(() =>
      expect(controls.calls().some((c) => c.command === 'get_cloud_storage')).toBe(true),
    );
    expect(container.querySelector('.cloud-panel')).toBeNull();
  });

  it('la unidad virtual de Google Drive enseña la caché y cómo reducirla', async () => {
    const { api, controls } = createMockIpc();
    controls.setCloudStorage(STORAGE);
    renderPanel(api, { letter: 'G', scanId: null, cloudDrive: true });
    expect(await screen.findByText('Caché de Google Drive')).toBeTruthy();
    expect(screen.getByText(/Transmitir archivos/)).toBeTruthy();
  });
});

// REQ-088: lista por carpetas, confirmación del backend y lo liberado de verdad.
describe('liberar espacio de la nube', () => {
  async function withScan() {
    const mock = createMockIpc();
    mock.controls.setCloudStorage(STORAGE);
    mock.controls.setFreeUp([
      {
        id: 0,
        root: 'OneDrive - Personal',
        folder: 'C:\\Users\\usuario\\OneDrive\\Fotos',
        bytes: 2 * GIB,
        files: 40,
      },
      {
        id: 1,
        root: 'OneDrive - Personal',
        folder: 'C:\\Users\\usuario\\OneDrive\\Docs',
        bytes: GIB,
        files: 5,
      },
    ]);
    const { scan_id } = await mock.api.startScan('C');
    await waitFor(async () => {
      await mock.api.getNode(scan_id, 0);
    });
    return { ...mock, scanId: scan_id };
  }

  it('no marca nada de entrada; libera solo las carpetas elegidas y enseña lo liberado', async () => {
    const { api, controls, scanId } = await withScan();
    const user = userEvent.setup();
    renderPanel(api, { letter: 'C', scanId });
    await user.click(
      await screen.findByRole('button', { name: 'Liberar espacio (sigue en la nube)' }),
    );
    const fotos = await screen.findByRole('checkbox', { name: /Fotos/ });
    expect((fotos as HTMLInputElement).checked).toBe(false);
    const run = screen.getByRole('button', { name: 'Liberar' });
    expect((run as HTMLButtonElement).disabled).toBe(true);
    await user.click(fotos);
    await user.click(run);
    expect(await screen.findByText('Espacio liberado')).toBeTruthy();
    const call = controls.calls().find((c) => c.command === 'run_free_up');
    expect(call?.args).toEqual({ scanId, groupIds: [0] });
  });

  it('«Cancelar» en la confirmación nativa no libera nada y deja la lista', async () => {
    const { api, controls, scanId } = await withScan();
    controls.setDialogAnswer('cancel');
    const user = userEvent.setup();
    renderPanel(api, { letter: 'C', scanId });
    await user.click(
      await screen.findByRole('button', { name: 'Liberar espacio (sigue en la nube)' }),
    );
    await user.click(await screen.findByRole('checkbox', { name: /Docs/ }));
    await user.click(screen.getByRole('button', { name: 'Liberar' }));
    await waitFor(() =>
      expect(controls.calls().some((c) => c.command === 'run_free_up')).toBe(true),
    );
    expect(screen.queryByText('Espacio liberado')).toBeNull();
    expect(screen.getByRole('checkbox', { name: /Docs/ })).toBeTruthy();
  });
});
