import { useEffect, useState } from 'react';

/** «41 s» o «2 min 41 s». */
export function clock(seconds: number): string {
  const m = Math.floor(seconds / 60);
  return m === 0 ? `${seconds} s` : `${m} min ${seconds % 60} s`;
}

/** Duración de algo terminado; nunca «0 s». */
export const formatDuration = (ms: number): string => clock(Math.max(1, Math.round(ms / 1000)));

/** Segundos desde `since`, al segundo. */
export function useElapsed(since: number | null): number | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (since === null) return undefined;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [since]);
  return since === null ? null : Math.max(0, Math.floor((now - since) / 1000));
}
