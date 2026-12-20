import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { App } from '../../app/App';
import { createMockIpc } from '../../ipc/mock';

describe('Acerca de (REQ-010, REQ-011)', () => {
  it('se abre desde la barra y enseña versión, Windows, desarrollador y licencia', async () => {
    const { api } = createMockIpc();
    const user = userEvent.setup();
    render(<App api={api} language="es" />);
    await user.click(await screen.findByRole('button', { name: 'Acerca de' }));

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Acerca de Spacewise');
    expect(await screen.findByText('0.5.0, instalada')).not.toBeNull();
    expect(screen.getByText('Compilación 26200, x64')).not.toBeNull();
    expect(screen.getByText('ZahiriNatZuke')).not.toBeNull();
    expect(screen.getByText('MIT')).not.toBeNull();
  });

  it('los enlaces mandan un nombre, nunca una dirección, y un fallo se dice', async () => {
    const { api, controls } = createMockIpc();
    const user = userEvent.setup();
    render(<App api={api} language="es" />);
    await user.click(await screen.findByRole('button', { name: 'Acerca de' }));
    for (const name of [
      'github.com/ZahiriNatZuke/spacewise',
      'Leer la licencia',
      'Informar de un error',
      'Proponer una idea',
    ]) {
      await user.click(screen.getByRole('button', { name }));
    }
    const links = controls.calls().filter((c) => c.command === 'open_link');
    expect(links.map((c) => c.args)).toEqual(
      ['repo', 'license', 'bug', 'idea'].map((link) => ({ link })),
    );

    // The guide opens in the app.
    await user.click(screen.getByRole('button', { name: 'Abrir la guía' }));
    expect(screen.getByRole('dialog', { name: 'Ayuda' })).not.toBeNull();
    expect(controls.calls().filter((c) => c.command === 'open_link')).toHaveLength(4);
    await user.keyboard('{Escape}');

    controls.failNext('open_link', 'Internal');
    await user.click(screen.getByRole('button', { name: 'Proponer una idea' }));
    expect((await screen.findByRole('alert')).textContent).toBe('No se pudo abrir el navegador.');
  });
});
