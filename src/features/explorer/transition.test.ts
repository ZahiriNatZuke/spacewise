import { describe, expect, it } from 'vitest';

import type { NodeView } from '../../ipc/types';
import { buildDatum, layout, type Geo, type Mode } from './layout';
import { frameOf, planMoves, type Scene } from './transition';

const STAGE = { width: 600, height: 400 };

function dir(id: number, size: number, children?: NodeView[]): NodeView {
  return {
    id,
    name: `n${id}`,
    kind: 'dir',
    category: 'other',
    logical: size,
    on_disk: size,
    protected: false,
    children,
  };
}

const CHILD = dir(2, 60, [dir(5, 40, [dir(7, 30, [dir(8, 30)])]), dir(6, 20)]);
const ROOT = dir(1, 100, [CHILD, dir(3, 40)]);

function scene(view: NodeView, mode: Mode): Scene {
  const datum = buildDatum(view, 'disk');
  const box: Geo = [0, 0, STAGE.width, STAGE.height];
  return { mode, rootKey: datum.key, pieces: layout(datum, mode, STAGE), box };
}

describe.each(['sunburst', 'treemap'] as const)('cambio de nivel en %s (REQ-016)', (mode) => {
  const outer = scene(ROOT, mode);
  const inner = scene(CHILD, mode);

  it('al entrar, lo que ya se veía sigue y lo demás sale', () => {
    const moves = planMoves(outer, inner)!;
    const kind = (key: string) => moves.find((move) => move.key === key)?.kind;
    expect(kind('n5')).toBe('stay');
    expect(kind('n6')).toBe('stay');
    expect(kind('n3')).toBe('out');
    expect(kind('n2')).toBe('out');
    // Cada pieza sale de donde estaba y acaba donde tiene que estar: ningún salto.
    for (const move of moves) {
      if (outer.pieces.has(move.key)) expect(move.from).toEqual(outer.pieces.get(move.key));
      if (inner.pieces.has(move.key)) expect(move.to).toEqual(inner.pieces.get(move.key));
      expect([...move.from, ...move.to].every(Number.isFinite)).toBe(true);
    }
  });

  it('subir es el camino de vuelta', () => {
    const moves = planMoves(inner, outer)!;
    expect(moves.find((move) => move.key === 'n3')!.kind).toBe('in');
    expect(moves.find((move) => move.key === 'n5')).toMatchObject({
      kind: 'stay',
      from: inner.pieces.get('n5'),
      to: outer.pieces.get('n5'),
    });
  });

  it('empieza y acaba en su sitio; lo que entra espera y lo que sale se va antes', () => {
    const moves = planMoves(outer, inner)!;
    const stay = moves.find((move) => move.kind === 'stay')!;
    const out = moves.find((move) => move.kind === 'out')!;
    expect(frameOf(stay, 0)).toEqual({ geo: stay.from, opacity: 1 });
    frameOf(stay, 1).geo.forEach((v, i) => expect(v).toBeCloseTo(stay.to[i]!));
    expect(frameOf(out, 0).opacity).toBe(1);
    expect(frameOf(out, 0.5).opacity).toBe(0);
    expect(frameOf({ ...stay, kind: 'in' }, 0.2).opacity).toBe(0);
    expect(frameOf({ ...stay, kind: 'in' }, 1).opacity).toBe(1);
  });

  it('entre carpetas que no están una dentro de la otra toca fundido', () => {
    expect(planMoves(outer, scene(dir(99, 10, [dir(98, 10)]), mode))).toBeNull();
    expect(planMoves(outer, outer)).toBeNull();
  });
});
