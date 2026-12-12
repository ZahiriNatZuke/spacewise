import { describe, expect, it } from 'vitest';

import type { DuplicateGroupDto } from '../../ipc/types';
import { canPick, copyKey, pickedBytes, selections, type CopyKey } from './duplicates-model';

const MIB = 1024 * 1024;

function group(tiers: (undefined | 'user_data')[]): DuplicateGroupDto {
  return {
    size: MIB,
    recoverable: (tiers.length - 1) * MIB,
    copies: tiers.map((tier, i) => ({
      node_id: i + 1,
      path: `D:\\c${i}.bin`,
      on_disk: MIB,
      modified_ms: 0,
      ...(tier === undefined ? {} : { tier }),
    })),
  };
}

const set = (...keys: CopyKey[]) => new Set<CopyKey>(keys);

describe('duplicados: qué se puede marcar (REQ-096)', () => {
  it('siempre queda al menos una copia sin marcar', () => {
    const g = group([undefined, undefined, undefined]);
    expect(canPick(g, 0, 0, set(), set(), false)).toBe(true);
    expect(canPick(g, 0, 2, set('0:0', '0:1'), set(), false)).toBe(false);
    // Lo ya marcado se puede desmarcar siempre.
    expect(canPick(g, 0, 1, set('0:0', '0:1'), set(), false)).toBe(true);
  });

  it('lo que ya está en la Papelera ni se marca ni cuenta como la copia que queda', () => {
    const g = group([undefined, undefined]);
    expect(canPick(g, 3, 0, set(), set('3:0'), false)).toBe(false);
    expect(canPick(g, 3, 1, set(), set('3:0'), false)).toBe(false);
  });

  it('una copia de Datos del usuario solo con el modo experto', () => {
    const g = group([undefined, 'user_data']);
    expect(canPick(g, 0, 1, set(), set(), false)).toBe(false);
    expect(canPick(g, 0, 1, set(), set(), true)).toBe(true);
  });

  it('la orden va por índices, ordenada, y suma los bytes en disco', () => {
    const picked = set(copyKey(2, 1), copyKey(0, 2), copyKey(0, 0));
    expect(selections(picked)).toEqual([
      { group: 0, copies: [0, 2] },
      { group: 2, copies: [1] },
    ]);
    const groups = [
      group([undefined, undefined, undefined]),
      group([]),
      group([undefined, undefined]),
    ];
    expect(pickedBytes(groups, picked)).toBe(3 * MIB);
  });
});
