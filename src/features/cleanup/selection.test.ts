import { describe, expect, it } from 'vitest';

import type { CandidateDto } from '../../ipc/types';
import { groupOf, offered, rowsOf, selectedIds, Sizes } from './selection';

function cand(id: number, fields: Partial<CandidateDto> = {}): CandidateDto {
  return {
    id,
    node_id: id,
    rule_id: `regla-${id}`,
    path: `C:\\${id}`,
    risk: 'seguro',
    method: 'recycle',
    regenerates: true,
    preselected: false,
    has_settings_action: false,
    actionability: { kind: 'executable' },
    permanent_delete_allowed: false,
    freeable_bytes: 100,
    logical_bytes: 100,
    files: 1,
    shared_files: 0,
    cloud_files: 0,
    unreadable_files: 0,
    from_tree_only: false,
    protected: false,
    ...fields,
  };
}

describe('grupos de la lista (REQ-002)', () => {
  it.each([
    ['se regenera', cand(1), 'recreate'],
    ['no se regenera', cand(1, { regenerates: false }), 'look'],
    ['con administrador', cand(1, { actionability: { kind: 'elevated' } }), 'admin'],
    ['guía', cand(1, { actionability: { kind: 'guide' } }), 'manual'],
    [
      'de red',
      cand(1, { actionability: { kind: 'informative', reason: 'network_volume' } }),
      'info',
    ],
    ['protegido', cand(1, { protected: true }), 'info'],
  ] as const)('%s', (_name, c, group) => {
    expect(groupOf(c, true)).toBe(group);
  });

  it('sin el ayudante de administrador, lo suyo pasa a «a mano»', () => {
    expect(groupOf(cand(1, { actionability: { kind: 'elevated' } }), false)).toBe('manual');
  });
});

describe('filas y cifras (REQ-003)', () => {
  it('las rutas de una regla forman una fila, salvo las que piden administrador', () => {
    const list = [
      cand(1, { rule_id: 'a', freeable_bytes: 10 }),
      cand(2, { rule_id: 'a', freeable_bytes: 30 }),
      cand(3, { rule_id: 'a', actionability: { kind: 'elevated' } }),
      cand(4, { rule_id: 'b', freeable_bytes: 25 }),
    ];
    const rows = rowsOf(list, true, new Sizes(list));
    expect(rows.map((r) => [r.key, r.bytes, r.items.map((c) => c.id)])).toEqual([
      ['admin:a', 100, [3]],
      ['recreate:a', 40, [2, 1]],
      ['recreate:b', 25, [4]],
    ]);
  });

  it('lo que está dentro de otra carpeta de la lista no se suma dos veces', () => {
    const list = [cand(1, { freeable_bytes: 100 }), cand(2, { freeable_bytes: 40, nested_in: 1 })];
    const sizes = new Sizes(list);
    expect(sizes.total(list)).toBe(100);
    expect(sizes.total([list[1]!])).toBe(40);
  });

  it('lo ya limpiado sale de la lista y se descuenta de la carpeta que lo contiene', () => {
    const list = [
      cand(1, { freeable_bytes: 100 }),
      cand(2, { freeable_bytes: 40, nested_in: 1 }),
      cand(3, { freeable_bytes: 0 }),
    ];
    const sizes = new Sizes(list, [2]);
    expect(offered(list, [2], sizes).map((c) => c.id)).toEqual([1]);
    expect(sizes.of(list[0]!)).toBe(60);
  });

  it('una cadena de anidados en bucle no deja la pantalla dando vueltas', () => {
    const list = [cand(1, { nested_in: 2 }), cand(2, { nested_in: 1 })];
    expect(() => new Sizes(list, [1]).total(list)).not.toThrow();
  });
});

describe('selección', () => {
  const list = [cand(1, { preselected: true }), cand(2), cand(3, { protected: true })];

  it('sin tocar nada vale lo preseleccionado más lo añadido desde Explorar', () => {
    expect([...selectedIds(null, [], list, true)]).toEqual([1]);
    expect([...selectedIds(null, [2], list, true)].sort()).toEqual([1, 2]);
  });

  it('lo protegido y lo que ya no está nunca cuentan', () => {
    expect([...selectedIds([2, 3, 99], [3], list, true)]).toEqual([2]);
  });
});
