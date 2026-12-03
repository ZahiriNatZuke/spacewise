import { expect, type Page } from '@playwright/test';

export type Lang = 'es' | 'en';

declare global {
  interface Window {
    __mockCalls?: () => string[];
    __pwned?: unknown;
  }
}

/** Abre la app con el simulador, en el idioma y tema pedidos, y espera a que carguen las unidades. */
export async function openApp(
  page: Page,
  options: {
    lang?: Lang;
    scheme?: 'light' | 'dark';
    hostile?: boolean;
    update?: string;
    portable?: boolean;
    patterns?: boolean;
  } = {},
) {
  const { lang = 'en', scheme = 'light', hostile = false, update, portable = false } = options;
  const query = new URLSearchParams();
  if (hostile) query.set('hostile', '1');
  if (update !== undefined) query.set('update', update);
  if (portable) query.set('portable', '1');
  await page.addInitScript((code) => window.localStorage.setItem('spacewise.language', code), lang);
  if (options.patterns === true) {
    await page.addInitScript(() => window.localStorage.setItem('spacewise.colorPatterns', 'on'));
  }
  await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
  await page.goto(`/?${query.toString()}`);
  await expect(page.locator('.rail-item[aria-pressed]').first()).toBeVisible();
}

export const text = {
  en: {
    scan: 'Scan this drive',
    recs: 'What can be freed',
    preview: 'Show preview',
    explorer: 'Explore',
    cleanup: 'Cleanup',
    settings: 'Settings',
    simulate: 'Simulate (touches nothing)',
    newTask: 'New task',
    back: 'Back to the list',
    clean: 'Clean',
    emptyBin: 'Empty the Recycle Bin…',
    formNew: 'New scheduled task',
  },
  es: {
    scan: 'Escanear este disco',
    recs: 'Qué se puede liberar',
    preview: 'Ver vista previa',
    explorer: 'Explorar',
    cleanup: 'Limpieza',
    settings: 'Ajustes',
    simulate: 'Simular (no toca nada)',
    newTask: 'Nueva tarea',
    back: 'Volver a la lista',
    clean: 'Limpiar',
    emptyBin: 'Vaciar la Papelera…',
    formNew: 'Nueva tarea programada',
  },
} as const;

/** Elige la unidad C y escanea; vuelve cuando el resumen ya muestra las recomendaciones. */
export async function scanDriveC(page: Page, lang: Lang = 'en') {
  await page.locator('.rail-item', { hasText: /^C:/ }).click();
  await page.getByRole('button', { name: text[lang].scan }).click();
  await expect(page.getByRole('heading', { name: text[lang].recs })).toBeVisible();
}

export async function mockCalls(page: Page): Promise<string[]> {
  return page.evaluate(() => window.__mockCalls?.() ?? []);
}

/** Cambia de vista con el atajo de teclado Alt+N. */
export async function goTo(page: Page, index: 1 | 2 | 3 | 4) {
  await page.keyboard.press(`Alt+${index}`);
}
