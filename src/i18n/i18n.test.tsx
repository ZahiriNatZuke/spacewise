import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';

import { createMockIpc } from '../ipc/mock';
import { App } from '../app/App';
import { formatBytes, pickLocalized } from './format';
import { detectLanguage, STORAGE_KEY, translate } from './index';

afterEach(() => {
  window.localStorage.clear();
  document.documentElement.lang = '';
});

describe('idioma de arranque', () => {
  it.each([
    ['es', 'es'],
    ['es-ES', 'es'],
    ['es-UY', 'es'],
    ['es_419', 'es'],
    ['en-US', 'en'],
    ['pt-BR', 'pt'],
    ['pt-PT', 'pt'],
    ['fr', 'fr'],
    ['fr-CA', 'fr'],
    ['it-IT', 'it'],
    ['de-DE', 'en'],
    ['fro', 'en'],
    ['ess', 'en'],
    ['', 'en'],
  ])('%s -> %s', (tag, expected) => {
    expect(detectLanguage(tag)).toBe(expected);
  });
});

describe('cambio de idioma sin reiniciar', () => {
  it('cambia los textos, el atributo lang y lo recuerda', async () => {
    const user = userEvent.setup();
    const { api } = createMockIpc();
    render(<App api={api} language="es" />);
    expect(await screen.findByRole('heading', { level: 1, name: 'Resumen' })).toBeTruthy();
    expect(document.documentElement.lang).toBe('es');

    // El selector de idioma vive en Ajustes, no en el riel.
    await user.click(screen.getByRole('button', { name: 'Ajustes' }));
    await user.selectOptions(await screen.findByRole('combobox', { name: 'Idioma' }), 'English');
    expect(screen.getByRole('heading', { level: 1, name: 'Settings' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Explore' })).toBeTruthy();
    expect(document.documentElement.lang).toBe('en');
    await waitFor(async () => expect((await api.getSettings()).settings.language).toBe('en'));
  });
});

describe('idioma en el backend', () => {
  it('lee el idioma de los ajustes', async () => {
    const { api } = createMockIpc();
    await api.setSettings({ ...(await api.getSettings()).settings, language: 'en' });
    render(<App api={api} />);
    expect(await screen.findByRole('heading', { level: 1, name: 'Summary' })).toBeTruthy();
  });

  it('migra una vez el valor viejo de localStorage y lo borra', async () => {
    const { api } = createMockIpc();
    window.localStorage.setItem(STORAGE_KEY, 'en');
    render(<App api={api} />);
    expect(await screen.findByRole('heading', { level: 1, name: 'Summary' })).toBeTruthy();
    expect((await api.getSettings()).settings.language).toBe('en');
    expect(window.localStorage.getItem(STORAGE_KEY)).toBeNull();
  });
});

describe('formato por idioma (REQ-038)', () => {
  const GB_AND_HALF = 1.5 * 1024 ** 3;

  it('1,5 GB en español frente a 1.5 GB en inglés', () => {
    expect(formatBytes(GB_AND_HALF, 'es')).toBe('1,5 GB');
    expect(formatBytes(GB_AND_HALF, 'en')).toBe('1.5 GB');
  });

  it('usa base 1024', () => {
    expect(formatBytes(1024, 'en')).toBe('1 KB');
    expect(formatBytes(1023, 'en')).toBe('1,023 B');
    expect(formatBytes(1024 ** 4, 'es')).toBe('1 TB');
  });

  it('el nombre de una regla sale en el idioma activo', () => {
    const rule = { es: 'Archivos temporales', en: 'Temporary files' };
    expect(pickLocalized(rule, 'es')).toBe('Archivos temporales');
    expect(pickLocalized(rule, 'en')).toBe('Temporary files');
  });

  it('los discos del simulador se ven con el tamaño del idioma', async () => {
    const { api } = createMockIpc();
    render(<App api={api} language="en" />);
    // Los discos del simulador salen con «N free» en inglés y «N libres» en español.
    expect((await screen.findAllByText(/ free$/)).length).toBeGreaterThan(0);
  });

  it('interpola parámetros y deja el marcador si falta', () => {
    expect(translate('es', 'drives.free', { size: '1,5 GB' })).toBe('1,5 GB libres');
    expect(translate('en', 'drives.free')).toBe('{size} free');
  });
});
