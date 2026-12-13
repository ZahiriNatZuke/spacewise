// Revisión de UI del 2026-12-12: orden de la barra (REQ-103), cabeceras que ordenan (REQ-104) y
// barra fijada al desplazarse (REQ-102).
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import type { CandidateDto, Category } from '../../ipc/types';
import { nextSort, sortCandidates } from '../cleanup/candidate-sort';
import { byBarOrder, SEGMENT_ORDER, type Segment, type SegmentKey } from './model';
import { Recommendations } from './Recommendations';
import { StowBar } from './StowBar';

const MIB = 1024 ** 2;
const GIB = 1024 ** 3;

function cand(
  id: number,
  category: Category,
  mib: number,
  extra: Partial<CandidateDto> = {},
): CandidateDto {
  return {
    id,
    rule_id: `regla-${id}`,
    name_es: `Fila ${id}`,
    name_en: `Row ${id}`,
    category,
    has_settings_action: false,
    node_id: id + 100,
    path: `C:\\Datos\\${id}`,
    risk: 'seguro',
    method: 'recycle',
    regenerates: true,
    actionability: { kind: 'executable' },
    preselected: false,
    permanent_delete_allowed: false,
    freeable_bytes: mib * MIB,
    logical_bytes: mib * MIB,
    files: 1,
    shared_files: 0,
    cloud_files: 0,
    unreadable_files: 0,
    from_tree_only: false,
    protected: false,
    ...extra,
  };
}

// Llegan por tamaño, como las manda el backend.
const ITEMS: CandidateDto[] = [
  cand(1, 'cache', 900, { risk: 'revisar', regenerates: true }),
  cand(2, 'system', 500, { risk: 'peligroso', regenerates: false }),
  cand(3, 'apps', 300, { risk: 'seguro', regenerates: true }),
  cand(4, 'other', 200, { risk: 'revisar', regenerates: false }),
  cand(5, 'apps', 700, { risk: 'seguro', regenerates: false }),
  cand(6, 'system', 100, { risk: 'seguro', regenerates: true }),
];

/** Los ids de las filas, en el orden en que se ven. */
function rowIds(): number[] {
  return Array.from(document.querySelectorAll<HTMLElement>('tr.cand-row[data-cand-id]')).map((r) =>
    Number(r.dataset.candId),
  );
}

function header(name: RegExp): HTMLElement {
  return screen.getByRole('columnheader', { name });
}

function Harness({ items = ITEMS }: { items?: CandidateDto[] }) {
  const [selected, setSelected] = useState<ReadonlySet<number>>(() => new Set([5]));
  const [active, setActive] = useState<SegmentKey | null>(null);
  return (
    <I18nProvider initial="es">
      <p data-testid="active">{active ?? 'none'}</p>
      <Recommendations
        items={items}
        selected={selected}
        onToggle={(id) =>
          setSelected((prev) => {
            const next = new Set(prev);
            if (!next.delete(id)) next.add(id);
            return next;
          })
        }
        active={active}
        onActive={setActive}
      />
    </I18nProvider>
  );
}

describe('orden de la tabla del Resumen (REQ-103)', () => {
  it('por defecto va por categoría en el orden de la barra y, dentro, de mayor a menor', () => {
    render(<Harness />);
    // apps (700, 300), system (500, 100), other (200), cache (900): el orden de SEGMENT_ORDER.
    expect(rowIds()).toEqual([5, 3, 2, 6, 4, 1]);
    expect(SEGMENT_ORDER.indexOf('apps')).toBeLessThan(SEGMENT_ORDER.indexOf('system'));
    expect(header(/Qué es/).getAttribute('aria-sort')).toBe('other');
  });

  it('el orden sale de SEGMENT_ORDER y una fila sin categoría cuenta como «Otros»', () => {
    const items = [cand(1, 'games', 1), cand(2, 'cloud', 5), cand(3, 'dev', 3)];
    const noCategory = { ...cand(4, 'other', 9), category: undefined };
    expect(byBarOrder([...items, noCategory]).map((c) => c.id)).toEqual([1, 3, 4, 2]);
  });
});

describe('cabeceras que ordenan (REQ-104)', () => {
  it('«Se libera» ordena de mayor a menor, luego de menor a mayor y luego vuelve a la barra', async () => {
    render(<Harness />);
    const button = within(header(/Se libera/)).getByRole('button');
    await userEvent.click(button);
    expect(rowIds()).toEqual([1, 5, 2, 3, 4, 6]);
    expect(header(/Se libera/).getAttribute('aria-sort')).toBe('descending');
    expect(header(/Qué es/).getAttribute('aria-sort')).toBeNull();
    await userEvent.click(button);
    expect(rowIds()).toEqual([6, 4, 3, 2, 5, 1]);
    expect(header(/Se libera/).getAttribute('aria-sort')).toBe('ascending');
    await userEvent.click(button);
    expect(rowIds()).toEqual([5, 3, 2, 6, 4, 1]);
    expect(header(/Se libera/).getAttribute('aria-sort')).toBeNull();
    expect(header(/Qué es/).getAttribute('aria-sort')).toBe('other');
  });

  it('«Riesgo» agrupa primero lo de más riesgo y luego lo seguro, sin perder el orden de la barra', async () => {
    render(<Harness />);
    const button = within(header(/Riesgo/)).getByRole('button');
    await userEvent.click(button);
    // peligroso (2), revisar (4, 1 en orden de barra), seguro (5, 3, 6).
    expect(rowIds()).toEqual([2, 4, 1, 5, 3, 6]);
    expect(header(/Riesgo/).getAttribute('aria-sort')).toBe('descending');
    await userEvent.click(button);
    expect(rowIds()).toEqual([5, 3, 6, 4, 1, 2]);
    expect(header(/Riesgo/).getAttribute('aria-sort')).toBe('ascending');
  });

  it('«Se regenera» pone primero los que sí y luego los que no, y al revés', async () => {
    render(<Harness />);
    const button = within(header(/Se regenera/)).getByRole('button');
    await userEvent.click(button);
    expect(rowIds()).toEqual([3, 6, 1, 5, 2, 4]);
    expect(header(/Se regenera/).getAttribute('aria-sort')).toBe('descending');
    await userEvent.click(button);
    expect(rowIds()).toEqual([5, 2, 4, 3, 6, 1]);
    expect(header(/Se regenera/).getAttribute('aria-sort')).toBe('ascending');
  });

  it('«Qué es» vuelve al orden de la barra desde cualquier orden', async () => {
    render(<Harness />);
    await userEvent.click(within(header(/Riesgo/)).getByRole('button'));
    await userEvent.click(within(header(/Qué es/)).getByRole('button'));
    expect(rowIds()).toEqual([5, 3, 2, 6, 4, 1]);
    expect(header(/Riesgo/).getAttribute('aria-sort')).toBeNull();
  });

  it('se maneja con el teclado', async () => {
    render(<Harness />);
    const button = within(header(/Se libera/)).getByRole('button');
    button.focus();
    await userEvent.keyboard('{Enter}');
    expect(header(/Se libera/).getAttribute('aria-sort')).toBe('descending');
    await userEvent.keyboard(' ');
    expect(header(/Se libera/).getAttribute('aria-sort')).toBe('ascending');
  });

  it('al reordenar se conservan la selección, el detalle abierto y el señalado', async () => {
    render(<Harness />);
    const row = (id: number) =>
      document.querySelector<HTMLElement>(`tr.cand-row[data-cand-id="${id}"]`) as HTMLElement;
    await userEvent.click(within(row(3)).getByRole('checkbox'));
    await userEvent.click(within(row(2)).getByRole('button', { name: /Ver detalles/ }));
    fireEvent.mouseEnter(row(6));
    expect(screen.getByTestId('active').textContent).toBe('system');

    // Un clic sin mover el puntero: la fila 6 sigue señalada.
    fireEvent.click(within(header(/Se libera/)).getByRole('button'));
    expect(rowIds()).toEqual([1, 5, 2, 3, 4, 6]);
    expect((within(row(5)).getByRole('checkbox') as HTMLInputElement).checked).toBe(true);
    expect((within(row(3)).getByRole('checkbox') as HTMLInputElement).checked).toBe(true);
    expect((within(row(1)).getByRole('checkbox') as HTMLInputElement).checked).toBe(false);
    expect(row(2).dataset.open).toBe('true');
    expect(row(1).dataset.dim).toBe('true');
    expect(row(6).dataset.dim).toBeUndefined();
  });

  it('el orden es estable y una fila protegida cuenta como la de más riesgo', () => {
    const items = [
      cand(1, 'apps', 5, { risk: 'peligroso' }),
      cand(2, 'apps', 5, { protected: true, risk: 'seguro' }),
      cand(3, 'apps', 5, { risk: 'peligroso' }),
    ];
    const risky = sortCandidates(items, { key: 'risk', dir: 'desc' });
    expect(risky.map((c) => c.id)).toEqual([2, 1, 3]);
    expect(sortCandidates(items, { key: 'size', dir: 'asc' }).map((c) => c.id)).toEqual([1, 2, 3]);
    expect(nextSort(null, 'risk')).toEqual({ key: 'risk', dir: 'desc' });
    expect(nextSort({ key: 'risk', dir: 'desc' }, 'risk')).toEqual({ key: 'risk', dir: 'asc' });
    expect(nextSort({ key: 'risk', dir: 'asc' }, 'risk')).toBeNull();
    expect(nextSort({ key: 'risk', dir: 'asc' }, 'size')).toEqual({ key: 'size', dir: 'desc' });
  });
});

describe('barra fijada al desplazarse (REQ-102)', () => {
  let callbacks: IntersectionObserverCallback[] = [];

  beforeEach(() => {
    callbacks = [];
    class FakeObserver {
      constructor(cb: IntersectionObserverCallback) {
        callbacks.push(cb);
      }
      observe() {}
      unobserve() {}
      disconnect() {}
      takeRecords() {
        return [];
      }
    }
    vi.stubGlobal('IntersectionObserver', FakeObserver);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  const segments: Segment[] = [
    { key: 'games', bytes: 20 * GIB, fraction: 0.2 },
    { key: 'apps', bytes: 30 * GIB, fraction: 0.3 },
    { key: 'system', bytes: 10 * GIB, fraction: 0.1 },
    { key: 'free', bytes: 40 * GIB, fraction: 0.4 },
  ];

  /** La barra de verdad sale por arriba (`top < 0`) o vuelve a verse. */
  function scroll(visible: boolean) {
    const entry = {
      isIntersecting: visible,
      boundingClientRect: { top: visible ? 10 : -80 },
      rootBounds: { top: 0 },
    } as unknown as IntersectionObserverEntry;
    act(() => {
      for (const cb of callbacks) cb([entry], {} as IntersectionObserver);
    });
  }

  const pin = () => document.querySelector<HTMLElement>('.stow-pin') as HTMLElement;
  const seg = (root: Element, key: string) =>
    root.querySelector<HTMLElement>(`.stow-seg[data-category="${key}"]`) as HTMLElement;

  it('aparece solo cuando la barra sale de la vista por arriba, sin cifras ni leyenda', () => {
    render(
      <I18nProvider initial="es">
        <StowBar segments={segments} capacity={100 * GIB} pin />
      </I18nProvider>,
    );
    expect(pin().dataset.on).toBe('false');
    expect(pin().getAttribute('aria-hidden')).toBe('true');
    scroll(false);
    expect(pin().dataset.on).toBe('true');
    // Solo los segmentos: ni escala, ni «usado de», ni leyenda, ni botones.
    expect(pin().querySelectorAll('.stow-seg')).toHaveLength(4);
    expect(pin().querySelector('.stow-scale, .stow-foot, .stow-legend, button')).toBeNull();
    scroll(true);
    expect(pin().dataset.on).toBe('false');
  });

  it('por debajo de la vista no se fija', () => {
    render(
      <I18nProvider initial="es">
        <StowBar segments={segments} capacity={100 * GIB} pin />
      </I18nProvider>,
    );
    const entry = {
      isIntersecting: false,
      boundingClientRect: { top: 900 },
      rootBounds: { top: 0 },
    } as unknown as IntersectionObserverEntry;
    act(() => {
      for (const cb of callbacks) cb([entry], {} as IntersectionObserver);
    });
    expect(pin().dataset.on).toBe('false');
  });

  it('sin `pin` no hay copia', () => {
    render(
      <I18nProvider initial="es">
        <StowBar segments={segments} capacity={100 * GIB} />
      </I18nProvider>,
    );
    expect(document.querySelector('.stow-pin')).toBeNull();
    expect(callbacks).toHaveLength(0);
  });

  it('señala la categoría igual que la barra: al pasar por encima y desde las filas', () => {
    const onActive = vi.fn();
    const { rerender } = render(
      <I18nProvider initial="es">
        <StowBar segments={segments} capacity={100 * GIB} pin />
      </I18nProvider>,
    );
    scroll(false);
    const bar = document.querySelector('.stow-bar') as HTMLElement;
    fireEvent.mouseEnter(seg(pin(), 'apps'));
    expect(seg(pin(), 'games').dataset.dim).toBe('true');
    expect(seg(pin(), 'apps').dataset.dim).toBe('false');
    expect(seg(bar, 'games').dataset.dim).toBe('true');
    expect(seg(bar, 'apps').dataset.dim).toBe('false');
    fireEvent.mouseLeave(pin().querySelector('.stow-pin-bar') as HTMLElement);
    expect(seg(pin(), 'games').dataset.dim).toBe('false');

    // Controlada desde fuera (una fila señalada): la copia atenúa lo mismo que la barra.
    rerender(
      <I18nProvider initial="es">
        <StowBar segments={segments} capacity={100 * GIB} pin active="system" onActive={onActive} />
      </I18nProvider>,
    );
    expect(seg(pin(), 'system').dataset.dim).toBe('false');
    expect(seg(pin(), 'apps').dataset.dim).toBe('true');
    fireEvent.mouseEnter(seg(pin(), 'games'));
    expect(onActive).toHaveBeenLastCalledWith('games');
  });
});

describe('zonas protegidas al final de la tabla', () => {
  const zone = {
    node_id: 900,
    name: 'Windows',
    path: 'C:\\Windows',
    name_es: 'Carpeta de Windows',
    name_en: 'Windows folder',
    on_disk: 30 * GIB,
    logical: 30 * GIB,
    is_dir: true,
  };
  const view = (active: SegmentKey | null) => (
    <I18nProvider initial="es">
      <Recommendations items={ITEMS} zones={[zone]} active={active} />
    </I18nProvider>
  );
  const zoneRow = () => document.querySelector<HTMLElement>('tr.cand-zone') as HTMLElement;

  it('siguen el señalado de la barra: sin categoría, se atenúan con cualquier categoría señalada', () => {
    const { rerender } = render(view(null));
    expect(zoneRow().dataset.dim).toBeUndefined();
    rerender(view('apps'));
    expect(zoneRow().dataset.dim).toBe('true');
    expect(
      document.querySelector<HTMLElement>('tr.cand-row[data-cand-id="5"]')!.dataset.dim,
    ).toBeUndefined();
    rerender(view('system'));
    expect(zoneRow().dataset.dim).toBe('true');
    rerender(view(null));
    expect(zoneRow().dataset.dim).toBeUndefined();
  });
});
