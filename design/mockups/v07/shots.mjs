// Shots of the 0.7 mockup over the real app (dev server with the simulator).
// Usage: node design/mockups/v07/shots.mjs <folder of the driver.js package> [base url]
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { chromium } from '@playwright/test';

const here = import.meta.dirname;
const pkg = process.argv[2];
const base = process.argv[3] ?? 'http://localhost:1421';
const read = (p) => readFileSync(p, 'utf8');

const browser = await chromium.launch();
async function open(scheme, query = '') {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, colorScheme: scheme, reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('spacewise.language', 'es'));
  await page.goto(`${base}/?${query}`);
  await page.locator('.rail-item[aria-pressed]').first().waitFor();
  await page.addStyleTag({ content: read(join(pkg, 'dist/driver.css')) + read(join(here, 'mockup.css')) });
  await page.addScriptTag({ content: read(join(pkg, 'dist/driver.js.iife.js')) });
  await page.evaluate(() => {
    const b = document.createElement('button');
    b.className = 'titlebar-button m-help-btn';
    b.textContent = '?';
    b.setAttribute('aria-label', 'Ayuda (F1)');
    document.querySelector('.titlebar-controls').prepend(b);
  });
  return page;
}
async function scan(page) {
  await page.locator('.rail-item', { hasText: /\(C:\)/ }).click();
  await page.getByRole('button', { name: 'Analizar ahora' }).click();
  await page.getByRole('button', { name: 'Elegir qué limpiar' }).waitFor();
}
const panel = (page, body, foot) =>
  page.evaluate(([b, f]) => {
    const el = document.createElement('aside');
    el.className = 'help-panel';
    el.innerHTML = `<header class="help-head"><h2>Ayuda</h2><button class="btn-ghost btn-sm">Cerrar</button></header>
      <div class="help-find"><input type="search" placeholder="Buscar en la ayuda"></div>
      <div class="help-body">${b}</div><footer class="help-foot">${f}</footer>`;
    document.body.append(el);
  }, [body, foot]);
const FOOT = '<button>Ver el recorrido</button><button class="link-btn">Informar de un error</button>';
const TOPIC = `<button class="link-btn">‹ Todos los temas</button><h3>Limpieza</h3>
  <p>Aquí eliges qué quitar y lo confirmas antes de que se toque nada. Casi todo va a la Papelera, así que puedes recuperarlo.</p>
  <h4>Elegir qué limpiar</h4><p>Cada fila dice cuánto ocupa y qué se pierde al quitarla.</p>
  <ul><li><b>Seguro:</b> se vuelve a crear solo cuando hace falta.</li><li><b>Revisar:</b> míralo antes, porque puede servirte.</li><li><b>Con administrador:</b> no pasa por la Papelera.</li></ul>
  <h4>Revisar y limpiar</h4><p>«Continuar» enseña la lista final. Hasta que no confirmes, no se borra nada.</p>`;
const TOPICS = ['Primer análisis y Resumen', 'Explorar el mapa', 'Duplicados', 'Limpieza', 'Papelera y borrado definitivo', 'Limpieza programada', 'Historial', 'Ajustes', 'Actualizaciones', 'Privacidad y problemas'];
const INDEX = `<ul class="help-topics">${TOPICS.map((x) => `<li><button>${x}</button></li>`).join('')}</ul>`;
const tour = (page, element, title, description, side, n) =>
  page.evaluate((o) => {
    const d = window.driver.js.driver({ animate: false, popoverClass: 'sw-tour', showProgress: true, overlayOpacity: 0.55, stagePadding: 6, stageRadius: 8, progressText: `${o.n} de 9`, nextBtnText: 'Siguiente', prevBtnText: 'Atrás', doneBtnText: 'Terminar',
      steps: [{ element: 'body' }, { element: o.element, popover: { title: o.title, description: o.description, side: o.side, align: 'start' } }, { element: 'body' }] });
    d.drive(1);
  }, { element, title, description, side, n });
const shot = (page, name) => page.waitForTimeout(400).then(() => page.screenshot({ path: join(here, `${name}.png`) }));

const CLEANUP = ['.rail-view[aria-current="page"]', 'Limpieza', 'Aquí eliges qué quitar. Nada se borra hasta que lo confirmes, y casi todo va a la Papelera.', 'right', 5];
const SUMMARY = ['.stow', 'En qué se va el espacio', 'Cada color es un tipo de contenido. Pulsa uno para ver qué hay dentro.', 'bottom', 3];
async function take(name, scheme, cleanup, draw) {
  const page = await open(scheme);
  await scan(page);
  if (cleanup) {
    await page.keyboard.press('Alt+3');
    await page.locator('.clean-row').first().waitFor();
  }
  await draw(page);
  await shot(page, `${name}-${scheme}`);
  await page.close();
}
async function welcome() {
  const page = await open('light', 'firstrun=1');
  await page.locator('.welcome-actions .btn-primary').waitFor();
  await page.evaluate(() => {
    const b = document.createElement('button');
    b.className = 'btn';
    b.textContent = 'Ver el recorrido';
    document.querySelector('.welcome-actions .btn-primary').after(b);
  });
  await shot(page, 'welcome-light');
}
const jobs = [welcome()];
for (const scheme of ['light', 'dark']) {
  jobs.push(
    take('help-topic', scheme, true, (p) => panel(p, TOPIC, FOOT)),
    take('help-index', scheme, false, (p) => panel(p, INDEX, FOOT)),
    take('tour-summary', scheme, false, (p) => tour(p, ...SUMMARY)),
    take('tour-cleanup', scheme, true, (p) => tour(p, ...CLEANUP)),
  );
}
const results = await Promise.allSettled(jobs);
await browser.close();
for (const r of results) if (r.status === 'rejected') { console.error(r.reason); process.exitCode = 1; }
