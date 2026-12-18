import { useEffect, useRef, useState } from 'react';

export type Group = 'general' | 'cleaning' | 'privacy' | 'advanced';
export const GROUPS: readonly Group[] = ['general', 'cleaning', 'privacy', 'advanced'];

/** Cuánto puede quedar un título por debajo del borde y seguir siendo el grupo que se está leyendo. */
const READING_LINE = 120;

/**
 * El grupo que se está leyendo: el último cuyo título pasó del borde de arriba, o el último de todos
 * al llegar al final. Pulsar el índice manda sobre esa cuenta, porque un grupo corto del final puede
 * no llegar nunca arriba.
 */
export function readingGroup(tops: readonly number[], atEnd: boolean): Group {
  if (atEnd) return GROUPS[GROUPS.length - 1]!;
  let index = 0;
  tops.forEach((top, i) => {
    if (top <= READING_LINE) index = i;
  });
  return GROUPS[index]!;
}

export function useGroups() {
  const all = useRef<HTMLDivElement>(null);
  const [group, setGroup] = useState<Group>('general');
  // Dónde dejó el desplazamiento el último clic en el índice.
  const placed = useRef<number | null>(null);

  useEffect(() => {
    const onScroll = (event: Event) => {
      const box = event.target;
      const list = all.current;
      if (!(box instanceof HTMLElement) || list === null || !box.contains(list)) return;
      if (placed.current === box.scrollTop) return;
      placed.current = null;
      const edge = box.getBoundingClientRect().top;
      const tops = GROUPS.map(
        (name) =>
          (list.querySelector(`[data-group='${name}']`)?.getBoundingClientRect().top ?? Infinity) -
          edge,
      );
      setGroup(readingGroup(tops, box.scrollTop + box.clientHeight >= box.scrollHeight - 1));
    };
    // Captura: el scroll no burbujea y la caja que se desplaza es del marco de la app.
    document.addEventListener('scroll', onScroll, true);
    return () => document.removeEventListener('scroll', onScroll, true);
  }, []);

  const goToGroup = (name: Group) => {
    setGroup(name);
    const section = all.current?.querySelector<HTMLElement>(`[data-group='${name}']`);
    section?.scrollIntoView?.({ block: 'start' });
    placed.current = section?.closest('.content')?.scrollTop ?? null;
    section?.querySelector<HTMLElement>('h2')?.focus({ preventScroll: true });
  };

  return { all, group, goToGroup };
}
