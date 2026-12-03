import { expect, type Page } from '@playwright/test';

export type Lang = 'es' | 'en';

declare global {
  interface Window {
    __mockCalls?: () => string[];
    __pwned?: unknown;
    __mockProgress?: (partial?: Record<string, unknown>) => void;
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
    /** El escaneo del simulador no acaba solo: la prueba lo mueve con `__mockProgress`. */
    holdscan?: boolean;
  } = {},
) {
  const { lang = 'en', scheme = 'light', hostile = false, update, portable = false } = options;
  const query = new URLSearchParams();
  if (hostile) query.set('hostile', '1');
  if (update !== undefined) query.set('update', update);
  if (portable) query.set('portable', '1');
  if (options.holdscan === true) query.set('holdscan', '1');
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
    recs: 'What you can recover',
    preview: 'Review cleanup',
    explorer: 'Explore',
    cleanup: 'Cleanup',
    settings: 'Settings',
    simulate: 'Simulate without deleting',
    reviewBack: 'Back to the list',
    newTask: 'New task',
    back: 'Back to the list',
    clean: 'Clean',
    emptyBin: 'Empty the Recycle Bin…',
    formNew: 'New scheduled task',
  },
  es: {
    scan: 'Escanear este disco',
    recs: 'Qué puedes recuperar',
    preview: 'Revisar limpieza',
    explorer: 'Explorar',
    cleanup: 'Limpieza',
    settings: 'Ajustes',
    simulate: 'Simular sin borrar',
    reviewBack: 'Volver a la lista',
    newTask: 'Nueva tarea',
    back: 'Volver a la lista',
    clean: 'Limpiar',
    emptyBin: 'Vaciar la Papelera…',
    formNew: 'Nueva tarea programada',
  },
} as const;

/** Elige la unidad C y escanea; vuelve cuando el resumen ya muestra las recomendaciones. */
export async function scanDriveC(page: Page, lang: Lang = 'en') {
  await page.locator('.rail-item', { hasText: /\(C:\)/ }).click();
  await page.getByRole('button', { name: text[lang].scan }).click();
  await expect(page.getByRole('heading', { name: text[lang].recs })).toBeVisible();
}

export async function mockCalls(page: Page): Promise<string[]> {
  return page.evaluate(() => window.__mockCalls?.() ?? []);
}

/** Cambia de vista con el atajo de teclado Alt+N (1 Resumen, 2 Explorar, 3 Limpieza, 4 Historial, 5 Ajustes). */
export async function goTo(page: Page, index: 1 | 2 | 3 | 4 | 5) {
  // Con el puntero parado sobre un bloque del Explorador, el panel de detalle sigue al puntero y no
  // al foco (el puntero manda, como en la maqueta): se aparta antes de cambiar de vista.
  await page.mouse.move(0, 0);
  await page.keyboard.press(`Alt+${index}`);
}

/**
 * Despliega todas las filas de la tabla de Limpieza o de Resumen: «Qué se pierde», la guía, la
 * acción oficial y «Abrir Configuración» viven en el detalle plegado de cada fila.
 */
export async function expandRows(page: Page) {
  const closed = page.locator('.cand-exp[aria-expanded="false"]');
  await expect(page.locator('.cand-exp').first()).toBeVisible();
  for (let guard = 0; guard < 200 && (await closed.count()) > 0; guard++) {
    await closed.first().click();
  }
  await expect(closed).toHaveCount(0);
}

/** Panel de detalle del explorador (antes un tooltip): sigue al bloque enfocado o señalado. */
/** Pantalla «Revisar limpieza» (antes era un diálogo de vista previa). */
export function reviewScreen(page: Page) {
  return page.locator('.review');
}

/** Migas de la ruta del Explorador, sin el botón «Subir un nivel» que ahora las precede. */
export function crumbButtons(page: Page) {
  return page.locator('.explorer-crumbs button:not(.explorer-up)');
}

export function explorerDetail(page: Page) {
  return page.locator('aside.explorer-detail');
}
