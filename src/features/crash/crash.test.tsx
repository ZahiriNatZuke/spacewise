import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import { CrashBoundary } from './CrashBoundary';

const calls = (controls: ReturnType<typeof createMockIpc>['controls'], command: string) =>
  controls.calls().filter((c) => c.command === command);

async function withCrash() {
  const mock = createMockIpc();
  mock.controls.crash('panic');
  render(<App api={mock.api} language="es" />);
  const dialog = await screen.findByRole('dialog', { name: 'Spacewise tuvo un error' });
  return { ...mock, dialog, user: userEvent.setup() };
}

afterEach(() => vi.restoreAllMocks());

describe('aviso de error fatal (REQ-013)', () => {
  it('lo cuenta sin archivo ni línea a la vista, y enseña el informe exacto al pedirlo', async () => {
    const { api, dialog, user } = await withCrash();
    const details = dialog.querySelector('details')!;
    expect(details.open).toBe(false);
    await user.click(within(dialog).getByText('Ver todo lo que se envía'));
    expect(details.open).toBe(true);
    const { reports } = await api.getCrashReports();
    expect(details.querySelector('pre')!.textContent).toBe(reports[0]!.payload);
  });

  it('las tres respuestas pesan lo mismo', async () => {
    const { dialog } = await withCrash();
    const buttons = within(dialog).getAllByRole('button');
    expect(buttons.map((b) => b.textContent)).toEqual([
      'No enviar nunca',
      'Solo esta vez',
      'Enviar siempre',
    ]);
    expect(new Set(buttons.map((b) => b.className)).size).toBe(1);
    // Ni el foco elige: un Enter sin querer no responde nada.
    // The dialog sets its focus in an effect, so it can arrive after the dialog is found.
    await waitFor(() => expect(document.activeElement?.tagName).toBe('SUMMARY'));
  });

  it.each([
    ['No enviar nunca', 'never', 'never'],
    ['Solo esta vez', 'once', 'ask'],
    ['Enviar siempre', 'always', 'always'],
  ])('«%s» responde por lo enseñado y cierra', async (name, answer, permission) => {
    const { api, controls, dialog, user } = await withCrash();
    const ids = (await api.getCrashReports()).reports.map((r) => r.id);
    await user.click(within(dialog).getByRole('button', { name }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(calls(controls, 'answer_crash_reports')[0]?.args).toEqual({ answer, ids });
    expect((await api.getSettings()).settings.crash_reports).toBe(permission);
  });

  it('si la respuesta no se guarda, el aviso sigue y lo dice', async () => {
    const { controls, dialog, user } = await withCrash();
    controls.failNext('answer_crash_reports', 'Internal');
    await user.click(within(dialog).getByRole('button', { name: 'Enviar siempre' }));
    expect((await within(dialog).findByRole('alert')).textContent).toContain('No se pudo guardar');
  });

  it('si la elección vale solo esta sesión, lo dice al cerrar', async () => {
    const { controls, dialog, user } = await withCrash();
    controls.setCrashSaved(false);
    await user.click(within(dialog).getByRole('button', { name: 'No enviar nunca' }));
    const told = await screen.findByRole('dialog', { name: 'Tu elección no se pudo guardar' });
    await user.click(within(told).getByRole('button', { name: 'Entendido' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('cerrarlo con Escape no responde por nadie', async () => {
    const { api, controls, user } = await withCrash();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(calls(controls, 'answer_crash_reports')).toEqual([]);
    expect((await api.getCrashReports()).reports).toHaveLength(1);
  });

  it('sin nada pendiente no sale', async () => {
    const { api, controls } = createMockIpc();
    render(<App api={api} language="es" />);
    await waitFor(() => expect(calls(controls, 'check_for_update')).toHaveLength(1));
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('caída de la interfaz (REQ-012)', () => {
  const Broken = (): never => {
    throw new Error('detalle privado');
  };

  it('queda una pantalla con salida y solo viaja el tipo de error', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const { api, controls } = createMockIpc();
    render(
      <I18nProvider initial="es">
        <CrashBoundary api={api}>
          <Broken />
        </CrashBoundary>
      </I18nProvider>,
    );
    expect(screen.getByRole('button', { name: 'Abrir de nuevo' })).not.toBeNull();
    expect(await screen.findByRole('dialog')).not.toBeNull();
    expect(calls(controls, 'record_ui_crash').map((c) => c.args)).toContainEqual({
      kind: 'render',
    });
    expect(JSON.stringify(controls.calls())).not.toContain('detalle privado');
  });

  // REQ-041: the window has no native frame, so the crash screen keeps the title bar.
  it('keeps the title bar with its window buttons', () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const { api } = createMockIpc();
    render(
      <I18nProvider initial="es">
        <CrashBoundary api={api}>
          <Broken />
        </CrashBoundary>
      </I18nProvider>,
    );
    expect(screen.getByRole('button', { name: 'Cerrar' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Minimizar' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Ayuda' })).toBeNull();
  });

  it('los errores sueltos se apuntan una vez por tipo y los avisos inofensivos no', () => {
    const { api, controls } = createMockIpc();
    render(
      <I18nProvider initial="es">
        <CrashBoundary api={api}>
          <p>bien</p>
        </CrashBoundary>
      </I18nProvider>,
    );
    act(() => {
      window.dispatchEvent(new ErrorEvent('error', { message: 'ResizeObserver loop limit' }));
    });
    expect(calls(controls, 'record_ui_crash')).toHaveLength(0);
    act(() => {
      window.dispatchEvent(new ErrorEvent('error', { message: 'x' }));
      window.dispatchEvent(new ErrorEvent('error', { message: 'y' }));
      window.dispatchEvent(new Event('unhandledrejection'));
    });
    expect(calls(controls, 'record_ui_crash').map((c) => c.args)).toEqual([
      { kind: 'error' },
      { kind: 'rejection' },
    ]);
  });
});
