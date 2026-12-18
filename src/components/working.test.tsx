import { act, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { Loader, nextBar } from './Loader';
import { ProgressBar } from './ProgressBar';

const lit = () =>
  [...document.querySelectorAll('.loader i')].map((i) => i.hasAttribute('data-lit'));

describe('animación de carga (REQ-007 de la 0.5)', () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('el amarillo pasa siempre a otra barra', () => {
    for (const from of [0, 1, 2]) {
      const seen = new Set([0, 0.49, 0.5, 0.99].map((r) => nextBar(from, () => r)));
      expect(seen.size).toBe(2);
      expect(seen.has(from)).toBe(false);
    }
  });

  it('hay una sola barra amarilla y cambia con el tiempo', () => {
    vi.useFakeTimers();
    render(<Loader />);
    expect(lit()).toEqual([true, false, false]);
    act(() => void vi.advanceTimersByTime(1000));
    expect(lit()[0]).toBe(false);
    expect(lit().filter(Boolean)).toHaveLength(1);
  });

  it('con «reducir animaciones» no se mueve', () => {
    vi.useFakeTimers();
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: query.includes('reduce'),
      media: query,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));
    render(<Loader />);
    act(() => void vi.advanceTimersByTime(5000));
    expect(lit()).toEqual([true, false, false]);
  });
});

describe('barra de progreso (REQ-006 de la 0.5)', () => {
  it('la luz va dentro de lo completado; sin avance recorre la barra vacía', () => {
    const { rerender, container } = render(<ProgressBar label="x" done={0} total={4} />);
    const bar = container.querySelector('.progress-bar')!;
    const fill = bar.querySelector('i')!;
    expect(bar.hasAttribute('data-empty')).toBe(true);
    rerender(<ProgressBar label="x" done={1} total={4} />);
    expect(bar.hasAttribute('data-empty')).toBe(false);
    expect(fill.style.inlineSize).toBe('25%');
  });
});
