import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import { StaleTasksNotice } from './StaleTasksNotice';

// REQ-100: una carpeta portable movida deja tareas que no hacen nada; se avisa al abrir.
describe('tareas de una portable movida', () => {
  it('avisa al abrir y se puede cerrar', async () => {
    const { api, controls } = createMockIpc();
    controls.setPortable(true);
    controls.setStaleTasks(2);
    const user = userEvent.setup();
    render(
      <I18nProvider initial="es">
        <StaleTasksNotice api={api} />
      </I18nProvider>,
    );
    expect(
      await screen.findByText(/Tareas programadas que ya no encuentran spacewise-cli.exe: 2/),
    ).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Entendido' }));
    expect(screen.queryByText(/ya no encuentran/)).toBeNull();
  });

  it('sin tareas rotas no dice nada', async () => {
    const { api, controls } = createMockIpc();
    const { container } = render(
      <I18nProvider initial="es">
        <StaleTasksNotice api={api} />
      </I18nProvider>,
    );
    await waitFor(() =>
      expect(controls.calls().some((c) => c.command === 'get_stale_tasks')).toBe(true),
    );
    expect(container.textContent).toBe('');
  });
});
