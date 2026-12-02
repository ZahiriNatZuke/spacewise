// spacewise — maquetas T25. Marco de ventana, riel, iconos y datos de ejemplo (sintéticos).
(function () {
  const q = new URLSearchParams(location.search);
  const tema = q.get("tema") || (matchMedia("(prefers-color-scheme: dark)").matches ? "oscuro" : "claro");
  document.documentElement.dataset.tema = tema;
  window.SW_Q = q;
})();

const SW_ICON = {
  resumen: '<path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h7"/>',
  explorar: '<rect x="2.5" y="2.5" width="11" height="11"/><path d="M8 2.5v11M8 7h5.5"/>',
  limpiar: '<path d="M3.5 4.5h9M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5"/>',
  historial: '<path d="M8 4.5V8l2.5 1.5"/><circle cx="8" cy="8" r="5.5"/>',
  ajustes: '<circle cx="8" cy="8" r="2"/><path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M3.6 12.4l1.2-1.2M11.2 4.8l1.2-1.2"/>',
  lock: '<rect x="3.5" y="7" width="9" height="6.5" rx="1"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>',
  copy: '<rect x="5.5" y="5.5" width="8" height="8" rx="1"/><path d="M10.5 5.5v-3h-8v8h3"/>',
  chev: '<path d="M6 3.5 10.5 8 6 12.5"/>',
  down: '<path d="M3.5 6 8 10.5 12.5 6"/>',
  rescan: '<path d="M13 8a5 5 0 1 1-1.6-3.7"/><path d="M13 2.5v3h-3"/>',
  folder: '<path d="M2.5 4.5h4l1.5 1.5h5.5v6.5h-11z"/>',
  up: '<path d="M8 12.5v-9M4 7.5l4-4 4 4"/>',
  x: '<path d="M4 4l8 8M12 4l-8 8"/>',
  info: '<circle cx="8" cy="8" r="5.5"/><path d="M8 7.2v3.6M8 5.2v.1"/>',
  terminal: '<path d="M3 4.5l3 3-3 3M7.5 11h5"/>',
  recycle: '<path d="M3.5 4.5h9M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5M7 7v4M9 7v4"/>',
};
function icon(n, cls = "i") { return `<svg class="${cls}" viewBox="0 0 16 16" aria-hidden="true">${SW_ICON[n]}</svg>`; }

// Categorías: clave → nombre y variable de color
const CATS = {
  sistema: { n: "Sistema", v: "--c-sistema" },
  apps: { n: "Aplicaciones", v: "--c-apps" },
  juegos: { n: "Juegos", v: "--c-juegos" },
  dev: { n: "Desarrollo", v: "--c-dev" },
  cache: { n: "Cachés y temporales", v: "--c-cache" },
  docs: { n: "Documentos y medios", v: "--c-docs" },
  nube: { n: "Nube", v: "--c-nube" },
  otros: { n: "Otros", v: "--c-otros" },
  nocont: { n: "Sistema y no contabilizado", v: "--c-nocont", hatch: true },
};
// Disco C: 465 GB, 285 GB usados
const DISK_C = { total: 465, parts: [["sistema", 32], ["apps", 38], ["juegos", 71], ["dev", 29], ["cache", 58], ["docs", 27], ["nube", 12], ["otros", 9], ["nocont", 9]] };

const fmt = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 0 });
function gb(n) { return n >= 1 ? `${fmt.format(n)} GB` : `${fmt.format(Math.round(n * 1024))} MB`; }

function renderShell(active, opts = {}) {
  const miniC = DISK_C.parts.map(([k, v]) => `<i style="width:${(v / DISK_C.total) * 100}%;background:var(${CATS[k].v})"></i>`).join("");
  const scanD = opts.scanning
    ? `<span class="scan-line"><span>Escaneando… 64 %</span><span class="num">0:41</span></span><span class="mini"><i style="width:64%;background:var(--rail-ink-2)"></i></span>`
    : `<span class="mini"><i style="width:52%;background:var(--rail-ink-2)"></i></span>`;
  const nav = [["resumen", "Resumen", "resumen.html"], ["explorar", "Explorar", "explorar.html"], ["limpiar", "Limpieza", "limpieza.html"], ["historial", "Historial", "#"]];
  const t = SW_Q.get("tema") ? `?tema=${SW_Q.get("tema")}` : "";
  const shell = document.createElement("div");
  shell.innerHTML = `
  <header class="titlebar">
    <div class="app"><span class="mark" aria-hidden="true"><i></i><i></i><i></i></span><b>spacewise</b></div>
    <div class="winctl" aria-hidden="true">
      <span><svg viewBox="0 0 10 10"><path d="M0 5h10"/></svg></span>
      <span><svg viewBox="0 0 10 10"><rect x="0.5" y="0.5" width="9" height="9"/></svg></span>
      <span><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10"/></svg></span>
    </div>
  </header>
  <nav class="rail" aria-label="Discos y secciones">
    <h2>Discos</h2>
    <a class="disk" href="resumen.html${t}" aria-current="${opts.scanning ? "false" : "true"}">
      <span class="dn">Windows (C:)</span><span class="ds num">465 GB</span>
      <span class="mini">${miniC}</span>
      <span class="ds" style="grid-column:1/-1">180 GB libres</span>
    </a>
    <a class="disk" href="resumen.html?estado=escaneo" aria-current="${opts.scanning ? "true" : "false"}">
      <span class="dn">Datos (D:)</span><span class="ds num">931 GB</span>
      ${scanD}
    </a>
    <h2>Ver</h2>
    <div class="nav">
      ${nav.map(([k, n, h]) => `<a href="${h}${h === "#" ? "" : t}" ${k === active ? 'aria-current="page"' : ""}>${icon(k)}<span>${n}</span></a>`).join("")}
    </div>
    <div class="spacer"></div>
    <div class="nav"><a href="#">${icon("ajustes")}<span>Ajustes</span></a></div>
    <p class="foot">Sin conexión a internet. Nada sale de este equipo.</p>
  </nav>`;
  const win = document.querySelector(".window");
  win.prepend(...shell.children);
}
