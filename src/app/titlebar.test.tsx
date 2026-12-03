import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { I18nProvider } from '../i18n';
import { TitleBar } from './TitleBar';

describe('barra de título propia', () => {
  it('tiene zona de arrastre y tres botones con nombre, en español', () => {
    const { container } = render(
      <I18nProvider initial="es">
        <TitleBar />
      </I18nProvider>,
    );
    expect(container.querySelector('[data-tauri-drag-region]')).not.toBeNull();
    for (const name of ['Minimizar', 'Maximizar', 'Cerrar']) {
      const button = screen.getByRole('button', { name });
      expect((button as HTMLButtonElement).type).toBe('button');
    }
  });

  it('en inglés los nombres también salen del i18n', () => {
    render(
      <I18nProvider initial="en">
        <TitleBar />
      </I18nProvider>,
    );
    for (const name of ['Minimize', 'Maximize', 'Close']) {
      expect(screen.getByRole('button', { name })).toBeTruthy();
    }
  });

  it('fuera de Tauri (mock web) los botones no hacen nada ni fallan', () => {
    render(
      <I18nProvider initial="es">
        <TitleBar />
      </I18nProvider>,
    );
    expect(() => screen.getByRole('button', { name: 'Cerrar' }).click()).not.toThrow();
  });
});
