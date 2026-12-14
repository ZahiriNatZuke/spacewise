// Cambio de nivel (REQ-016): cada pieza va de su sitio viejo al nuevo. Lo que entra nace dentro de
// la carpeta que se abre y lo que sale se aparta con ella, como un acercamiento. Solo cuentas: quien
// pinta es `MapChart`.
import type { Geo, Mode } from './layout';

export interface Scene {
  mode: Mode;
  /** Clave de la carpeta que se mira. */
  rootKey: string;
  pieces: ReadonlyMap<string, Geo>;
  /** Todo el dibujo, en el mosaico. */
  box: Geo;
}

export interface Move {
  key: string;
  from: Geo;
  to: Geo;
  kind: 'in' | 'out' | 'stay';
}

const FULL = Math.PI * 2;
const clamp = (v: number) => Math.min(1, Math.max(0, v));

/** Lleva lo que está dentro de `frame` a ocupar todo el dibujo. */
function zoom(mode: Mode, frame: Geo, box: Geo, geo: Geo): Geo {
  if (mode === 'sunburst') {
    const turn = (a: number) => clamp((a - frame[0]) / (frame[1] - frame[0])) * FULL;
    return [turn(geo[0]), turn(geo[1]), geo[2] - frame[2] - 1, 0];
  }
  return carry(geo, frame, box);
}

/** Lo contrario: mete el dibujo entero dentro de `frame`. */
function unzoom(mode: Mode, frame: Geo, box: Geo, geo: Geo): Geo {
  if (mode === 'sunburst') {
    const turn = (a: number) => frame[0] + (a / FULL) * (frame[1] - frame[0]);
    return [turn(geo[0]), turn(geo[1]), geo[2] + frame[2] + 1, 0];
  }
  return carry(geo, box, frame);
}

function carry(geo: Geo, from: Geo, to: Geo): Geo {
  const kx = to[2] / from[2];
  const ky = to[3] / from[3];
  return [
    to[0] + (geo[0] - from[0]) * kx,
    to[1] + (geo[1] - from[1]) * ky,
    geo[2] * kx,
    geo[3] * ky,
  ];
}

const hasArea = (mode: Mode, geo: Geo) =>
  mode === 'sunburst' ? geo[1] > geo[0] : geo[2] > 0 && geo[3] > 0;

/** Los movimientos de una vista a otra; `null` si no están una dentro de la otra (toca fundido). */
export function planMoves(prev: Scene, next: Scene): Move[] | null {
  if (prev.mode !== next.mode || prev.rootKey === next.rootKey) return null;
  const { mode } = next;
  const opened = prev.pieces.get(next.rootKey);
  const closed = next.pieces.get(prev.rootKey);
  const frame = opened ?? closed;
  if (frame === undefined || !hasArea(mode, frame)) return null;
  const forward = opened !== undefined;
  const toNew = (geo: Geo) =>
    forward ? zoom(mode, frame, next.box, geo) : unzoom(mode, frame, prev.box, geo);
  const toOld = (geo: Geo) =>
    forward ? unzoom(mode, frame, next.box, geo) : zoom(mode, frame, prev.box, geo);
  const moves: Move[] = [];
  for (const [key, from] of prev.pieces) {
    if (!next.pieces.has(key)) moves.push({ key, from, to: toNew(from), kind: 'out' });
  }
  for (const [key, to] of next.pieces) {
    const from = prev.pieces.get(key);
    moves.push({ key, from: from ?? toOld(to), to, kind: from === undefined ? 'in' : 'stay' });
  }
  return moves;
}

/** Sale rápido y llega despacio. */
const ease = (t: number) => 1 - (1 - t) ** 4;

/** Sitio y opacidad de una pieza en el momento `t` (de 0 a 1). */
export function frameOf({ from, to, kind }: Move, t: number): { geo: Geo; opacity: number } {
  const s = ease(clamp(t));
  const at = (i: 0 | 1 | 2 | 3) => from[i] + (to[i] - from[i]) * s;
  // Lo que sale se va pronto; lo que entra espera a que haya sitio.
  const opacity = kind === 'stay' ? 1 : kind === 'in' ? clamp((t - 0.3) / 0.5) : 1 - clamp(t / 0.4);
  return { geo: [at(0), at(1), at(2), at(3)], opacity };
}
