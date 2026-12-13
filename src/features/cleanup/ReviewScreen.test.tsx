import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { CandidateDto, CleanReportDto, DriveDto, PreviewDto } from '../../ipc/types';
import { ReviewScreen } from './ReviewScreen';

async function setup(
  drive: DriveDto | null = null,
  tweak: (preview: PreviewDto) => void = () => undefined,
) {
  const mock = createMockIpc();
  const { scan_id } = await mock.api.startScan('C');
  await Promise.resolve();
  const page = await mock.api.getRecommendations(scan_id, 0, 50);
  const candidates = new Map<number, CandidateDto>(page.items.map((c) => [c.id, c]));
  const ids = page.items
    .filter((c) => c.actionability.kind === 'executable' && c.preselected)
    .map((c) => c.id);
  const preview: PreviewDto = await mock.api.buildPreview(scan_id, ids);
  tweak(preview);
  const done: CleanReportDto[] = [];
  const user = userEvent.setup();
  const { unmount } = render(
    <I18nProvider initial="es">
      <ReviewScreen
        api={mock.api}
        preview={preview}
        scanId={scan_id}
        candidates={candidates}
        drive={drive}
        backTo="summary"
        onBack={() => undefined}
        onDone={(report) => done.push(report)}
      />
    </I18nProvider>,
  );
  return { ...mock, user, preview, done, unmount };
}

describe('ReviewScreen: casillas por limpieza', () => {
  it('el subtítulo usa el nombre del disco como el riel: «Windows (C:)» o «D:» sin etiqueta', async () => {
    const base = {
      root: 'C:\\',
      class: 'fixed',
      recycle_bin: false,
      scannable: true,
      total_bytes: 100,
      free_bytes: 50,
    } as const;
    const { unmount } = await setup({ ...base, letter: 'C', label: 'Windows' });
    expect(screen.getByText('Windows (C:)')).toBeTruthy();
    unmount();
    await setup({ ...base, letter: 'D' });
    expect(screen.getByText('D:')).toBeTruthy();
  });

  it('«Volver al resumen» cuando la revisión viene del Resumen', async () => {
    await setup();
    expect(screen.getByRole('button', { name: 'Volver al resumen' })).toBeTruthy();
  });

  it('desmarcar una limpieza rehace el plan sin ella y baja las cifras del panel', async () => {
    const { user, controls } = await setup();
    const panel = screen.getByRole('complementary', { name: 'Se liberarán' });
    expect(within(panel).getByText('en 2 limpiezas')).toBeTruthy();
    const boxes = screen.getAllByRole('checkbox', { name: /^Incluir / }) as HTMLInputElement[];
    expect(boxes).toHaveLength(2);
    expect(boxes.every((b) => b.checked)).toBe(true);
    await user.click(boxes[0]!);
    await within(panel).findByText('en 1 limpieza');
    expect(boxes[0]!.checked).toBe(false);
    expect(boxes[0]!.closest('.review-card')!.getAttribute('data-excluded')).toBe('true');
    const builds = controls.calls().filter((c) => c.command === 'build_preview');
    expect(builds).toHaveLength(2);
    await user.click(within(panel).getByRole('button', { name: /^Limpiar/ }));
    const run = controls.calls().find((c) => c.command === 'run_cleanup')!;
    expect((run.args as { candidateIds: number[] }).candidateIds).toHaveLength(1);
  });

  it('sin ninguna limpieza marcada no se puede confirmar, y volver a marcar la deja lista', async () => {
    const { user } = await setup();
    const panel = screen.getByRole('complementary', { name: 'Se liberarán' });
    const boxes = screen.getAllByRole('checkbox', { name: /^Incluir / });
    await user.click(boxes[0]!);
    await user.click(boxes[1]!);
    expect(
      (within(panel).getByRole('button', { name: /^Limpiar/ }) as HTMLButtonElement).disabled,
    ).toBe(true);
    await user.click(boxes[0]!);
    await within(panel).findByText('en 1 limpieza');
    expect(
      (within(panel).getByRole('button', { name: /^Limpiar/ }) as HTMLButtonElement).disabled,
    ).toBe(false);
  });

  it('el motivo de «versión desconocida» sale en español, compuesto con los datos', async () => {
    await setup(null, (preview) => {
      const item = preview.items.find((i) => i.command !== undefined)!;
      item.command = {
        ...item.command!,
        verification: 'unknown',
        reason:
          'folder writable by the current user: C:/nvm4w/nodejs; version 11.16.0 of npm is not in the table',
        reasons: [
          { code: 'folder_writable', params: { path: 'C:/nvm4w/nodejs' } },
          { code: 'version_not_in_table', params: { version: '11.16.0', tool: 'npm' } },
        ],
      };
    });
    const text = document.body.textContent ?? '';
    expect(text).toContain('La carpeta es escribible por tu usuario: C:/nvm4w/nodejs');
    expect(text).toContain('La versión 11.16.0 de npm no está en la tabla de versiones conocidas');
    expect(text).not.toContain('is not in the table');
  });

  it('el motivo de una herramienta «no confiable» sale en español, no en inglés', async () => {
    await setup(null, (preview) => {
      const item = preview.items.find((i) => i.command !== undefined)!;
      item.command = {
        ...item.command!,
        verification: 'untrusted',
        reason: 'no JS entry point; reparse point inside the package: `lib/x`',
        reasons: [
          { code: 'no_js_entry', params: {} },
          { code: 'reparse_point', params: { rel: 'lib/x' } },
        ],
      };
    });
    const text = document.body.textContent ?? '';
    expect(text).toContain('La herramienta no tiene punto de entrada JS');
    expect(text).toContain('Punto de reanálisis dentro del paquete: «lib/x»');
    expect(text).not.toContain('no JS entry point');
  });
});
