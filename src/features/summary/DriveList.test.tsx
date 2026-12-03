import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import type { DriveDto } from '../../ipc/types';
import { DriveList, unsupportedFormat } from './DriveList';

const base: DriveDto = {
  letter: 'E',
  root: 'E:\\',
  class: 'removable',
  total_bytes: 64,
  free_bytes: 30,
};

// Decisión del 2026-12-03: solo se escanean unidades NTFS.
describe('unidades que no se pueden escanear', () => {
  it('FAT32 y exFAT no se escanean; NTFS y un formato ilegible sí', () => {
    expect(unsupportedFormat({ ...base, filesystem: 'FAT32' })).toBe('FAT32');
    expect(unsupportedFormat({ ...base, filesystem: 'exFAT' })).toBe('exFAT');
    expect(unsupportedFormat({ ...base, filesystem: 'NTFS' })).toBeNull();
    expect(unsupportedFormat({ ...base, filesystem: 'ntfs' })).toBeNull();
    expect(unsupportedFormat(base)).toBeNull();
  });

  it('la lista muestra la unidad exFAT con «Formato no compatible»', () => {
    render(
      <I18nProvider>
        <DriveList drives={[{ ...base, filesystem: 'exFAT' }]} selected={null} onSelect={vi.fn()} />
      </I18nProvider>,
    );
    expect(
      screen.getByText(/Formato no compatible \(exFAT\)|Unsupported format \(exFAT\)/),
    ).toBeTruthy();
  });
});
