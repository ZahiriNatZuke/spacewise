import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import { ExpertBanner } from './ExpertBanner';
import { ExpertModeProvider } from './expert-mode';
import { ExpertModeSection } from './ExpertModeSection';

function setup() {
  const mock = createMockIpc();
  const user = userEvent.setup();
  render(
    <I18nProvider initial="es">
      <ExpertModeProvider api={mock.api}>
        <ExpertBanner />
        <ExpertModeSection />
      </ExpertModeProvider>
    </I18nProvider>,
  );
  return { ...mock, user };
}

const toggle = () =>
  screen.getByRole('checkbox', { name: 'Activar el modo experto' }) as HTMLInputElement;

describe('Modo experto (REQ-090)', () => {
  it('arranca apagado y sin franja', async () => {
    const { controls } = setup();
    await waitFor(() =>
      expect(controls.calls().map((c) => c.command)).toContain('get_expert_mode'),
    );
    expect(toggle().checked).toBe(false);
    expect(screen.queryByText(/Modo experto activado/)).toBeNull();
    expect(screen.getByText(/Se apaga al cerrar la app/)).toBeTruthy();
  });

  it('si el diálogo nativo se cancela sigue apagado y se dice', async () => {
    const { user, controls } = setup();
    controls.setDialogAnswer('cancel');
    await user.click(toggle());
    await screen.findByText('No se activó el modo experto.');
    expect(toggle().checked).toBe(false);
    expect(controls.expertMode()).toBe(false);
    expect(screen.queryByText(/Modo experto activado/)).toBeNull();
  });

  it('confirmado enseña la franja, que lo apaga con un clic', async () => {
    const { user, controls } = setup();
    await user.click(toggle());
    await screen.findByText(/Modo experto activado/);
    expect(toggle().checked).toBe(true);
    expect(controls.expertMode()).toBe(true);

    await user.click(screen.getByRole('button', { name: 'Apagar' }));
    await waitFor(() => expect(screen.queryByText(/Modo experto activado/)).toBeNull());
    expect(toggle().checked).toBe(false);
    expect(controls.expertMode()).toBe(false);
  });

  it('fuera del proveedor no pinta nada', () => {
    render(
      <I18nProvider initial="es">
        <ExpertBanner />
        <ExpertModeSection />
      </I18nProvider>,
    );
    expect(screen.queryByRole('checkbox')).toBeNull();
  });
});
