import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import type { DriveDto } from '../../ipc/types';
import { canScan, DriveList, hasMft, unsupportedFormat } from './DriveList';

const base: DriveDto = {
  letter: 'E',
  root: 'E:\\',
  class: 'removable',
  recycle_bin: false,
  scannable: true,
  total_bytes: 64,
  free_bytes: 30,
};

// Lo decide el backend (`scannable`): en un disco fijo solo NTFS (decisión del 2026-12-03); en
// extraíbles (USB y discos externos) y en red, cualquier formato (REQ-098, REQ-099); la unidad
// virtual de la nube, nunca (REQ-087).
describe('unidades que no se pueden escanear', () => {
  it('un disco fijo FAT32 o exFAT no se escanea; NTFS y un formato ilegible sí', () => {
    const fixed: DriveDto = { ...base, class: 'fixed' };
    expect(unsupportedFormat({ ...fixed, filesystem: 'FAT32', scannable: false })).toBe('FAT32');
    expect(unsupportedFormat({ ...fixed, filesystem: 'exFAT', scannable: false })).toBe('exFAT');
    expect(unsupportedFormat({ ...base, filesystem: 'NTFS' })).toBeNull();
    expect(unsupportedFormat(base)).toBeNull();
    expect(canScan({ ...base, class: 'network', filesystem: 'FAT32' })).toBe(true);
  });

  it('la unidad virtual de Google Drive no se escanea, pero no por su formato', () => {
    const cloud: DriveDto = {
      ...base,
      class: 'fixed',
      filesystem: 'FAT32',
      scannable: false,
      cloud: 'google_drive',
    };
    expect(canScan(cloud)).toBe(false);
    expect(unsupportedFormat(cloud)).toBeNull();
    render(
      <I18nProvider initial="es">
        <DriveList
          drives={[cloud, { ...base, letter: 'Z', class: 'network', filesystem: 'NTFS' }]}
          selected={null}
          onSelect={vi.fn()}
        />
      </I18nProvider>,
    );
    expect(screen.getByText('Nube (Google Drive)')).toBeTruthy();
    expect(screen.getByText('Red')).toBeTruthy();
    expect(screen.queryByText(/Formato no compatible/)).toBeNull();
  });

  it('un USB en exFAT o FAT32 se analiza, pero sin MFT: nada de análisis como administrador', () => {
    for (const filesystem of ['exFAT', 'FAT32']) {
      const usb: DriveDto = { ...base, filesystem };
      expect(canScan(usb)).toBe(true);
      expect(unsupportedFormat(usb)).toBeNull();
      expect(hasMft(usb)).toBe(false);
    }
    expect(hasMft({ ...base, filesystem: 'NTFS' })).toBe(true);
    expect(hasMft(base)).toBe(true);
  });

  it('la lista muestra la unidad fija exFAT con «Formato no compatible»', () => {
    render(
      <I18nProvider>
        <DriveList
          drives={[{ ...base, class: 'fixed', filesystem: 'exFAT', scannable: false }]}
          selected={null}
          onSelect={vi.fn()}
        />
      </I18nProvider>,
    );
    expect(
      screen.getByText(/Formato no compatible \(exFAT\)|Unsupported format \(exFAT\)/),
    ).toBeTruthy();
  });
});
