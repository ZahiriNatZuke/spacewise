import { useCallback, useEffect, useState } from 'react';

import type { CandidateDto, DisabledRuleDto, IpcApi, ProtectedZoneDto } from '../../ipc/types';

const PAGE = 500;

export interface Recommendations {
  items: readonly CandidateDto[];
  zones: readonly ProtectedZoneDto[];
  disabled: readonly DisabledRuleDto[];
}

async function readAll(api: IpcApi, scanId: number): Promise<Recommendations> {
  const items: CandidateDto[] = [];
  let zones: readonly ProtectedZoneDto[] = [];
  let disabled: readonly DisabledRuleDto[] = [];
  for (;;) {
    const page = await api.getRecommendations(scanId, items.length, PAGE);
    if (items.length === 0) {
      zones = page.protected_zones ?? [];
      disabled = page.disabled;
    }
    items.push(...page.items);
    if (page.items.length === 0 || items.length >= page.total) break;
  }
  return { items, zones, disabled };
}

/**
 * Todas las recomendaciones de un análisis. Se vuelven a pedir cuando el motor las recalcula
 * (`revision`): sus ids cambian, y los de la lista anterior no valen.
 */
export function useRecommendations(api: IpcApi, scanId: number | null, revision: number) {
  const [loaded, setLoaded] = useState<{ key: string; data: Recommendations | 'error' } | null>(
    null,
  );
  const [attempt, setAttempt] = useState(0);
  const key = `${scanId}:${revision}:${attempt}`;
  useEffect(() => {
    if (scanId === null) return undefined;
    let alive = true;
    readAll(api, scanId).then(
      (data) => {
        if (alive) setLoaded({ key, data });
      },
      () => {
        if (alive) setLoaded({ key, data: 'error' });
      },
    );
    return () => {
      alive = false;
    };
  }, [api, scanId, key]);
  const retry = useCallback(() => setAttempt((n) => n + 1), []);
  return { data: loaded?.key === key ? loaded.data : null, retry };
}
