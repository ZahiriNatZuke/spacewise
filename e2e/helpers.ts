import { expect, type Page } from '@playwright/test';

import type { Language } from '../src/i18n/languages';

/** Languages with the texts the journeys look for; the rest only open the app. */
export type Lang = 'es' | 'en';

declare global {
  interface Window {
    __mockCalls?: () => string[];
    __pwned?: unknown;
    __mockProgress?: (partial?: Record<string, unknown>) => void;
    __mockFinish?: (outcome?: string) => void;
    __mockFail?: (command: string, code: string) => void;
    __mockHeal?: () => void;
  }
}

/** Abre la app con el simulador, en el idioma y tema pedidos, y espera a que carguen las unidades. */
export async function openApp(
  page: Page,
  options: {
    lang?: Language;
    scheme?: 'light' | 'dark';
    hostile?: boolean;
    update?: string;
    portable?: boolean;
    patterns?: boolean;
    /** El escaneo del simulador no acaba solo: la prueba lo mueve con `__mockProgress`. */
    holdscan?: boolean;
    /** Con una unidad virtual de Google Drive en G:. */
    cloud?: boolean;
    /** Con dos herramientas permitidas, una de antes de la 0.4. */
    tools?: boolean;
    /** Arranca con un informe de error pendiente. */
    crash?: boolean;
    /** La limpieza del simulador se queda en su último paso. */
    holdclean?: boolean;
  } = {},
) {
  const { lang = 'en', scheme = 'light', hostile = false, update, portable = false } = options;
  const query = new URLSearchParams();
  if (hostile) query.set('hostile', '1');
  if (update !== undefined) query.set('update', update);
  if (portable) query.set('portable', '1');
  if (options.holdclean === true) query.set('holdclean', '1');
  if (options.crash === true) query.set('crash', '1');
  if (options.holdscan === true) query.set('holdscan', '1');
  if (options.cloud === true) query.set('cloud', '1');
  if (options.tools === true) query.set('tools', '1');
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
    scan: 'Scan now',
    recs: 'Choose what to clean',
    next: 'Continue',
    confirmTitle: 'This is what will be cleaned',
    back: 'Back to choosing',
    done: 'Back to Cleanup',
    settings: 'Settings',
    groups: ['General', 'What gets cleaned', 'Privacy', 'Advanced'],
    deleteData: 'Delete local data…',
    simulate: 'Simulate without deleting',
    schedule: 'Schedule…',
    newTask: 'New task',
    formNew: 'New scheduled task',
    emptyBin: 'Empty the Recycle Bin…',
    viewMap: 'View the map',
  },
  es: {
    scan: 'Analizar ahora',
    recs: 'Elegir qué limpiar',
    next: 'Continuar',
    confirmTitle: 'Esto es lo que se va a limpiar',
    back: 'Volver a elegir',
    done: 'Volver a Limpieza',
    settings: 'Ajustes',
    groups: ['General', 'Qué se limpia', 'Privacidad', 'Avanzado'],
    deleteData: 'Borrar datos locales…',
    simulate: 'Simular sin borrar',
    schedule: 'Programar…',
    newTask: 'Nueva tarea',
    formNew: 'Nueva tarea programada',
    emptyBin: 'Vaciar la Papelera…',
    viewMap: 'Ver el mapa',
  },
} as const;

/** Elige la unidad C y analiza; vuelve cuando el resumen ya ofrece elegir qué limpiar. */
export async function scanDriveC(page: Page, lang: Lang = 'en') {
  await page.locator('.rail-item', { hasText: /\(C:\)/ }).click();
  await page.getByRole('button', { name: text[lang].scan }).click();
  await expect(page.getByRole('button', { name: text[lang].recs })).toBeVisible();
}

export async function mockCalls(page: Page): Promise<string[]> {
  return page.evaluate(() => window.__mockCalls?.() ?? []);
}

/** Cambia de vista con el atajo de teclado Alt+N (1 Resumen, 2 Explorar, 3 Limpieza, 4 Historial, 5 Ajustes). */
export async function goTo(page: Page, index: 1 | 2 | 3 | 4 | 5 | 6 | 7) {
  // Con el puntero parado sobre una pieza del mapa, al volver quedaría señalada: se aparta antes.
  await page.mouse.move(0, 0);
  await page.keyboard.press(`Alt+${index}`);
}

/** Despliega las carpetas de todas las filas de Limpieza. */
export async function expandRows(page: Page) {
  await expect(page.locator('.clean-open').first()).toBeVisible();
  // Lo que se hace a mano y lo protegido vienen plegados en bloque.
  for (const more of await page.locator('.clean-more > summary').all()) await more.click();
  const closed = page.locator('.clean-open[aria-expanded="false"]');
  for (let guard = 0; guard < 200 && (await closed.count()) > 0; guard++) {
    await closed.first().click();
  }
  await expect(closed).toHaveCount(0);
}

/** Paso «Confirmar» de Limpieza. */
export function confirmScreen(page: Page) {
  return page.locator('.clean.confirm');
}

/** Migas de la ruta del Explorador, sin el botón «Subir un nivel» que ahora las precede. */
export function crumbButtons(page: Page) {
  return page.locator('.explorer-crumbs button:not(.explorer-up)');
}

/** Entra en la pieza con doble clic, cuando el mapa ya está quieto. */
export async function enterBlock(page: Page, selector = '.explorer-block') {
  await expect(page.locator('.explorer-frame [data-moving]')).toHaveCount(0);
  await page.locator(selector).first().dispatchEvent('dblclick');
}

/** Panel fijo de Explorar: la pieza elegida o, si no hay, la carpeta en la que se está. */
export function explorerDetail(page: Page) {
  return page.locator('aside.explorer-detail');
}
