// Mapa de carpetas del último análisis de cada unidad, guardado en este equipo para que Explorar
// siga funcionando cuando el análisis ya no está en memoria (solo se guarda uno a la vez y ninguno
// sobrevive a un reinicio). Guarda solo las carpetas grandes que Explorar enseña: nombre, categoría
// y tamaños. Los archivos nunca se guardan: cada carpeta los suma a «otros» (cuántos y cuánto, sin
// nombres). Va en `localStorage`, dentro del perfil de WebView2 que «Borrar datos locales» elimina.
import type { Category, ExplorerView, IpcApi, NodeId, NodeView } from '../../ipc/types';

const PREFIX = 'spacewise.folderMap.';
const VERSION = 1;
/** Profundidad que se pide al backend al guardar: la máxima que sirve (validate::MAX_DEPTH). */
export const MAP_DEPTH = 8;
/** Límites de lo que se acepta al leer, para que una entrada dañada no cuelgue la app. */
const MAX_NODES = 5000;
const MAX_CHILDREN = 64;
const MAX_NAME = 512;
const LETTER = /^[A-Z]$/;
const CATEGORIES: ReadonlySet<string> = new Set<Category>([
  'games',
  'apps',
  'system',
  'dev',
  'other',
  'cache',
  'personal',
  'cloud',
  'unaccounted',
  'free',
]);

/** Una carpeta guardada. Los nombres de campo cortos mantienen pequeña la entrada. */
export interface MapFolder {
  /** Nombre de la carpeta (la raíz guarda la de la unidad, como `C:\`). */
  n: string;
  c: Category;
  /** Bytes lógicos y bytes en disco. */
  l: number;
  d: number;
  /** Zona protegida. */
  p?: true;
  /** Subcarpetas grandes, de mayor a menor. */
  k?: MapFolder[];
  /** Archivos y carpetas pequeñas juntos: cuántos y sus bytes. */
  o?: [count: number, logical: number, onDisk: number];
}

export interface FolderMap {
  version: typeof VERSION;
  letter: string;
  /** Cuándo terminó el análisis (ms desde la época Unix). */
  finishedAtMs: number;
  root: MapFolder;
}

function keyOf(letter: string): string {
  return `${PREFIX}${letter.toUpperCase()}`;
}

function count(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

/** Convierte un nodo de la vista del backend en carpeta guardada, sin ningún nombre de archivo. */
function fold(node: NodeView): MapFolder {
  const out: MapFolder = { n: node.name, c: node.category, l: node.logical, d: node.on_disk };
  if (node.protected) out.p = true;
  let others: [number, number, number] = node.others
    ? [node.others.count, node.others.logical, node.others.on_disk]
    : [0, 0, 0];
  const kids: MapFolder[] = [];
  for (const child of node.children ?? []) {
    if (child.kind === 'dir') {
      kids.push(fold(child));
    } else {
      others = [others[0] + 1, others[1] + child.logical, others[2] + child.on_disk];
    }
  }
  if (kids.length > 0) out.k = kids;
  if (others[0] > 0) out.o = others;
  return out;
}

/** Construye el mapa desde la vista de la raíz del análisis pedida a `MAP_DEPTH`. */
export function buildFolderMap(
  view: ExplorerView,
  letter: string,
  finishedAtMs: number,
): FolderMap {
  return { version: VERSION, letter: letter.toUpperCase(), finishedAtMs, root: fold(view.root) };
}

function isFolder(value: unknown, depth: number, budget: { left: number }): value is MapFolder {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  budget.left -= 1;
  if (budget.left < 0 || depth > MAP_DEPTH) return false;
  const v = value as Record<string, unknown>;
  if (typeof v.n !== 'string' || v.n.length === 0 || v.n.length > MAX_NAME) return false;
  if (typeof v.c !== 'string' || !CATEGORIES.has(v.c)) return false;
  if (!count(v.l) || !count(v.d)) return false;
  if (v.p !== undefined && v.p !== true) return false;
  if (v.o !== undefined) {
    if (!Array.isArray(v.o) || v.o.length !== 3 || !v.o.every(count) || v.o[0] === 0) return false;
  }
  if (v.k !== undefined) {
    if (!Array.isArray(v.k) || v.k.length === 0 || v.k.length > MAX_CHILDREN) return false;
    if (!v.k.every((child) => isFolder(child, depth + 1, budget))) return false;
  }
  return true;
}

/** Lee y valida lo guardado; cualquier cosa rara (versión, forma, otra letra) cuenta como nada. */
export function loadFolderMap(letter: string): FolderMap | null {
  let raw: string | null;
  try {
    raw = window.localStorage.getItem(keyOf(letter));
  } catch {
    return null;
  }
  if (raw === null) return null;
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return null;
  }
  if (typeof value !== 'object' || value === null) return null;
  const v = value as Record<string, unknown>;
  const ok =
    v.version === VERSION &&
    typeof v.letter === 'string' &&
    LETTER.test(v.letter) &&
    v.letter === letter.toUpperCase() &&
    count(v.finishedAtMs) &&
    isFolder(v.root, 0, { left: MAX_NODES });
  return ok ? (value as FolderMap) : null;
}

/** Guarda el mapa; si el almacenamiento falla (lleno, deshabilitado), solo se pierde Explorar sin análisis. */
export function saveFolderMap(map: FolderMap): void {
  try {
    window.localStorage.setItem(keyOf(map.letter), JSON.stringify(map));
  } catch {
    // Sin almacenamiento, Explorar pedirá un análisis nuevo la próxima vez.
  }
}

/** Numera las carpetas en preorden: la raíz es 0, como en un análisis en memoria. */
function index(root: MapFolder): MapFolder[] {
  const byId: MapFolder[] = [];
  const walk = (folder: MapFolder) => {
    byId.push(folder);
    folder.k?.forEach(walk);
  };
  walk(root);
  return byId;
}

/**
 * La API de Explorar servida desde un mapa guardado: `getNode` responde desde el mapa y se rechaza
 * todo lo que necesita el análisis en memoria (abrir una carpeta, candidatos de limpieza).
 */
export function folderMapApi(api: IpcApi, map: FolderMap): IpcApi {
  const byId = index(map.root);
  const ids = new Map<MapFolder, NodeId>(byId.map((folder, id) => [folder, id]));
  const toView = (folder: MapFolder, depth: number): NodeView => {
    const view: NodeView = {
      id: ids.get(folder) ?? 0,
      name: folder.n,
      kind: 'dir',
      category: folder.c,
      logical: folder.l,
      on_disk: folder.d,
      protected: folder.p === true,
    };
    if (folder.o !== undefined) {
      view.others = { count: folder.o[0], logical: folder.o[1], on_disk: folder.o[2] };
    }
    if (folder.k !== undefined) {
      if (depth > 0) view.children = folder.k.map((child) => toView(child, depth - 1));
      else view.more = true;
    }
    return view;
  };
  const refuse = () => Promise.reject(new Error('saved scan: not available'));
  const served: Partial<IpcApi> = {
    getNode: (_scanId, nodeId, depth = 3) => {
      const folder = byId[nodeId];
      if (folder === undefined) return Promise.reject(new Error('saved scan: unknown folder'));
      const levels = Math.min(Math.max(Math.floor(depth), 1), MAP_DEPTH);
      return Promise.resolve({ version: 1, root: toView(folder, levels) });
    },
    getRecommendations: refuse,
    openInExplorer: refuse,
  };
  return Object.assign(Object.create(api) as IpcApi, served);
}
