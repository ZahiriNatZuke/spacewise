import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import type { DriveDto } from '../../ipc/types';
import { canScan, DriveList, unsupportedFormat } from './DriveList';

const base: DriveDto = {
  letter: 'E',
  root: 'E:\\',
  class: 'removable',
  recycle_bin: false,
  scannable: true,
  total_bytes: 64,
  free_bytes: 30,
};

// Decisión del 2026-12-03: solo se escanean unidades NTFS. Lo decide el backend (`scannable`);
// en red se escanea cualquier formato (REQ-099) y la unidad virtual de la nube nunca (REQ-087).
describe('unidades que no se pueden escanear', () => {
  it('FAT32 y exFAT no se escanean; NTFS y un formato ilegible sí', () => {
    expect(unsupportedFormat({ ...base, filesystem: 'FAT32', scannable: false })).toBe('FAT32');
    expect(unsupportedFormat({ ...base, filesystem: 'exFAT', scannable: false })).toBe('exFAT');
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

  it('la lista muestra la unidad exFAT con «Formato no compatible»', () => {
    render(
      <I18nProvider>
        <DriveList
          drives={[{ ...base, filesystem: 'exFAT', scannable: false }]}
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
