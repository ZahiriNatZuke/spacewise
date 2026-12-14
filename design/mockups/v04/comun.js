// Spacewise 0.4 — piezas comunes de las maquetas. Datos inventados.
const Q = new URLSearchParams(location.search);
const raiz = document.documentElement;
raiz.dataset.tema = Q.get("tema") || (matchMedia("(prefers-color-scheme: dark)").matches ? "oscuro" : "claro");

const ICONO = {
  resumen: '<path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h7"/>',
  explorar: '<rect x="2.5" y="2.5" width="11" height="11"/><path d="M8 2.5v11M8 7h5.5"/>',
  limpiar: '<path d="M3.5 4.5h9M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5"/>',
  historial: '<path d="M8 4.5V8l2.5 1.5"/><circle cx="8" cy="8" r="5.5"/>',
  ajustes: '<path d="M2.5 5h6M11.5 5h2M2.5 11h2M7.5 11h6"/><circle cx="10" cy="5" r="1.5"/><circle cx="6" cy="11" r="1.5"/>',
  candado: '<rect x="3.5" y="7" width="9" height="6.5" rx="1"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>',
  chev: '<path d="M6 3.5 10.5 8 6 12.5"/>',
  subir: '<path d="M8 12.5v-9M4 7.5l4-4 4 4"/>',
  aviso: '<path d="M8 2.5 14 13H2zM8 6.5v3M8 11.2v.1"/>',
  listo: '<path d="M3 8.5 6.5 12 13 4.5"/>',
};
const icono = (n) => `<svg class="i" viewBox="0 0 16 16" aria-hidden="true">${ICONO[n]}</svg>`;

const f1 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const f0 = new Intl.NumberFormat("es-ES", { useGrouping: "always" });
const gb = (n) => (n >= 1 ? `${f1.format(n)} GB` : `${f0.format(Math.round(n * 1024))} MB`);

function ventana(activo) {
  const nav = [
    ["resumen", "Resumen", "pantallas.html#resumen"],
    ["explorar", "Explorar", "anillos.html"],
    ["limpiar", "Limpieza", "limpieza.html"],
    ["historial", "Historial", "pantallas.html#historial"],
    ["ajustes", "Ajustes", "pantallas.html#ajustes"],
  ];
  const mini = [["juegos", 43], ["docs", 11], ["dev", 8], ["otros", 6]];
  const cabeza = document.createElement("header");
  cabeza.className = "titlebar";
  cabeza.innerHTML = `<div class="app"><span class="mark" aria-hidden="true"><i></i><i></i><i></i></span><b>Spacewise</b></div>
    <div class="winctl" aria-hidden="true">
      <span><svg viewBox="0 0 10 10"><path d="M0 5h10"/></svg></span>
      <span><svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9"/></svg></span>
      <span><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0 0 10"/></svg></span></div>`;
  const riel = document.createElement("nav");
  riel.className = "rail";
  riel.setAttribute("aria-label", "Discos y secciones");
  riel.innerHTML = `<h2>Discos</h2>
    <div class="disk"><span class="dn">Windows (C:)</span><span class="ds num">465 GB</span>
      <span class="mini"><i style="width:65%;background:var(--rail-ink-2)"></i></span>
      <span class="ds" style="grid-column:1/-1">162,8 GB libres</span></div>
    <div class="disk" data-d aria-current="true"><span class="dn">Data (D:)</span><span class="ds num">931 GB</span>
      <span class="mini">${mini.map(([c, w]) => `<i style="width:${w}%;background:var(--c-${c})"></i>`).join("")}</span>
      <span class="ds" id="libres-riel" style="grid-column:1/-1">288,7 GB libres</span></div>
    <h2>Nube</h2>
    <a class="disk" data-n href="pantallas.html#nube"><span class="dn">Google Drive (G:)</span><span class="ds" style="grid-column:1/-1">5,8 GB en este equipo</span></a>
    <h2>Secciones</h2>
    ${nav.map(([k, n, h]) => `<a class="nav" data-v="${k}" href="${h}">${icono(k)}${n}</a>`).join("")}`;
  // Se conserva el tema elegido al pasar de una maqueta a la otra.
  riel.addEventListener("click", (ev) => {
    const a = ev.target.closest("a");
    // Dentro de la misma página basta con el ancla: no se recarga.
    if (a && a.pathname !== location.pathname) a.search = `?tema=${raiz.dataset.tema}`;
    else if (a) { ev.preventDefault(); location.hash = a.hash; }
  });
  document.querySelector(".window").prepend(cabeza, riel);
  marcar(activo);
}
function marcar(v) {
  document.querySelectorAll(".rail [data-v]").forEach((a) => (a.dataset.v === v ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current")));
  document.querySelector("[data-d]").setAttribute("aria-current", v !== "nube");
  document.querySelector("[data-n]").setAttribute("aria-current", v === "nube");
}

function opcionTema(alCambiar) {
  const caja = document.querySelector(".maqueta");
  caja.insertAdjacentHTML("afterbegin", `<fieldset><legend>Maqueta · Tema</legend>
    ${["claro", "oscuro"].map((t) => `<label><input type="radio" name="tema" value="${t}" ${raiz.dataset.tema === t ? "checked" : ""}>${t}</label>`).join("")}</fieldset>`);
  caja.addEventListener("change", (ev) => {
    if (ev.target.name !== "tema") return;
    raiz.dataset.tema = ev.target.value;
    alCambiar?.();
  });
}
