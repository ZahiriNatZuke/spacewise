// Ajustes de la v0.1.1 a partir de lo que reportó quien probó la app: filtrar por categoría desde la
// barra, «elegir todas», espacio libre al día tras limpiar, aviso de cachés de shaders y estados con
// punto de color en vez de cuadrito.
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { INITIAL_STATE, reducer } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import type { CandidateDto, CleanReportDto, PreviewDto } from '../../ipc/types';
import { cleanedCandidateIds } from '../cleanup/cleanup-model';
import { ReviewScreen } from '../cleanup/ReviewScreen';
import { segmentKeyOf } from './model';

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});

async function scanned() {
  const mock = createMockIpc();
  render(<App api={mock.api} language="es" />);
  await userEvent.click(await screen.findByRole('button', { name: /Escanear este disco/ }));
  await screen.findByRole('table', { name: 'Qué puedes recuperar' });
  return mock;
}

const rows = () =>
  Array.from(document.querySelectorAll<HTMLElement>('tr.cand-row:not(.cand-zone)'));
const categoryOf = (row: HTMLElement) =>
  segmentKeyOf(
    (row.querySelector('.cand-sw')!.getAttribute('data-category') ?? undefined) as never,
  );

describe('filtrar la lista con la barra', () => {
  it('un clic en una categoría de la leyenda deja solo sus filas, y «Ver todas» las devuelve', async () => {
    await scanned();
    const all = rows().length;
    // Una categoría que tenga filas y también segmento en la barra.
    const legend = document.querySelector<HTMLElement>('.stow-legend')!;
    const item = Array.from(legend.querySelectorAll<HTMLButtonElement>('button')).find((b) =>
      rows().some(
        (r) => categoryOf(r) === b.querySelector('.swatch')?.getAttribute('data-category'),
      ),
    )!;
    const category = item.querySelector('.swatch')!.getAttribute('data-category');
    expect(item.getAttribute('aria-pressed')).toBe('false');
    await userEvent.click(item);
    expect(item.getAttribute('aria-pressed')).toBe('true');
    const shown = rows();
    expect(shown.length).toBeLessThan(all);
    expect(shown.every((r) => categoryOf(r) === category)).toBe(true);
    const status = screen.getByText(/^Solo «.+»: \d+ de \d+ limpiezas\.$/);
    expect(status).toBeTruthy();
    // Las zonas protegidas no son de ninguna categoría: con filtro no salen.
    expect(document.querySelectorAll('tr.cand-zone')).toHaveLength(0);
    await userEvent.click(screen.getByRole('button', { name: 'Ver todas' }));
    expect(rows()).toHaveLength(all);
    expect(item.getAttribute('aria-pressed')).toBe('false');
  });

  it('un clic en el segmento de la barra filtra igual, y otro clic lo suelta', async () => {
    await scanned();
    const all = rows().length;
    const bar = screen.getByRole('group', { name: 'En qué se usa el disco' });
    const seg = Array.from(bar.querySelectorAll<HTMLElement>('[data-category]')).find((s) =>
      rows().some((r) => categoryOf(r) === s.getAttribute('data-category')),
    )!;
    const category = seg.getAttribute('data-category');
    expect(seg.tagName).toBe('BUTTON');
    // El teclado filtra con la leyenda: el segmento no suma una parada de tabulación.
    expect(seg.tabIndex).toBe(-1);
    await userEvent.click(seg);
    expect(rows().every((r) => categoryOf(r) === category)).toBe(true);
    await userEvent.click(seg);
    expect(rows()).toHaveLength(all);
  });

  it('«Libre» no filtra: no tiene filas', async () => {
    await scanned();
    const bar = screen.getByRole('group', { name: 'En qué se usa el disco' });
    const free = bar.querySelector<HTMLElement>('[data-category="free"]')!;
    expect(free.tagName).toBe('DIV');
    const legendFree = Array.from(
      document.querySelectorAll<HTMLButtonElement>('.stow-legend button'),
    ).find((b) => b.querySelector('.swatch')?.getAttribute('data-category') === 'free')!;
    expect(legendFree.hasAttribute('aria-pressed')).toBe(false);
  });
});

describe('«Elegir todas» en la cabecera', () => {
  it('marca todas las filas ejecutables y vuelve a desmarcarlas', async () => {
    await scanned();
    const all = screen.getByRole('checkbox', { name: 'Elegir todas' }) as HTMLInputElement;
    const boxes = () =>
      (screen.getAllByRole('checkbox') as HTMLInputElement[]).filter((b) => b !== all);
    // Arranca con la preselección: algunas sí y otras no.
    expect(all.checked).toBe(false);
    expect(all.indeterminate).toBe(true);
    await userEvent.click(all);
    expect(boxes().every((b) => b.checked)).toBe(true);
    expect(all.checked).toBe(true);
    await userEvent.click(all);
    expect(boxes().every((b) => !b.checked)).toBe(true);
    expect(screen.getByText('Nada seleccionado. Marca lo que quieras limpiar.')).toBeTruthy();
  });
});

describe('estados con punto de color', () => {
  it('«Se regenera» lleva un punto con su texto, sin nada que parezca una casilla', async () => {
    await scanned();
    for (const row of rows()) {
      const regen = row.querySelector<HTMLElement>('.regen')!;
      expect(['yes', 'no']).toContain(regen.dataset.regen);
      expect(regen.querySelector('input')).toBeNull();
      expect(regen.textContent).toMatch(/^(Sí|No)$/);
    }
  });
});

describe('después de limpiar', () => {
  it('se relee el espacio libre, lo limpiado sale del Resumen y se avisa de que el reparto es de antes', async () => {
    const { controls } = await scanned();
    const before = rows().length;
    const listed = () => controls.calls().filter((c) => c.command === 'list_drives').length;
    const listedBefore = listed();
    const dock = document.querySelector('.summary-dock') as HTMLElement;
    const marked = (screen.getAllByRole('checkbox') as HTMLInputElement[]).filter(
      (b) => b.checked && b.getAttribute('aria-label') !== 'Elegir todas',
    ).length;
    await userEvent.click(within(dock).getByRole('button', { name: /Revisar limpieza/ }));
    const panel = await screen.findByRole('complementary', { name: 'Se limpiarán' });
    await userEvent.click(within(panel).getByRole('button', { name: /^Limpiar/ }));
    await screen.findByText('Resultado');
    await waitFor(() => expect(listed()).toBeGreaterThan(listedBefore));
    await userEvent.click(screen.getByRole('button', { name: 'Volver al resumen' }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    expect(rows()).toHaveLength(before - marked);
    expect(screen.getByText(/^Ya limpiaste .+ desde este análisis/)).toBeTruthy();
  });

  it('al ir a otro disco y volver, lo limpiado sigue sin ofrecerse', async () => {
    await scanned();
    const before = rows().length;
    const dock = document.querySelector('.summary-dock') as HTMLElement;
    await userEvent.click(within(dock).getByRole('button', { name: /Revisar limpieza/ }));
    const panel = await screen.findByRole('complementary', { name: 'Se limpiarán' });
    await userEvent.click(within(panel).getByRole('button', { name: /^Limpiar/ }));
    await screen.findByText('Resultado');
    await userEvent.click(screen.getByRole('button', { name: 'Volver al resumen' }));
    await screen.findByRole('table', { name: 'Qué puedes recuperar' });
    const after = rows().length;
    expect(after).toBeLessThan(before);

    await userEvent.click(screen.getByRole('button', { name: /^D:|\(D:\)/ }));
    await waitFor(() =>
      expect(screen.queryByRole('table', { name: 'Qué puedes recuperar' })).toBeNull(),
    );
    await userEvent.click(screen.getAllByRole('button', { name: /\(C:\)/ })[0]!);
    expect(await screen.findByText(/^Ya limpiaste .+ desde este análisis/)).toBeTruthy();
    expect(rows()).toHaveLength(after);
  });

  it('lo que sabe el registro manda sobre lo que vio la pantalla', () => {
    const base = { ...INITIAL_STATE, drive: 'C', scanId: 3, picked: [1, 2, 5] };
    const since = { scan_id: 3, ids: [2], bytes: 7, freed_by_category: [0, 0, 0, 7, 0, 0, 0, 0] };
    const known = reducer(base, { type: 'cleaned-known', since });
    expect(known.cleaned).toEqual({
      scanId: 3,
      ids: [2],
      bytes: 7,
      freed: since.freed_by_category,
    });
    expect(known.picked).toEqual([1, 5]);
    expect(reducer(known, { type: 'cleaned-known', since: { ...since, scan_id: 9 } })).toBe(known);
    // Con el registro vacío (no se pudo escribir) vale lo que se vio limpiar.
    const none = { ...since, ids: [], bytes: 0 };
    expect(reducer(known, { type: 'cleaned-known', since: none })).toBe(known);
  });

  it('un análisis nuevo quita el aviso del guardado que no se pudo abrir', () => {
    const failed = reducer({ ...INITIAL_STATE, drive: 'D' }, { type: 'saved-failed', letter: 'D' });
    expect(failed.savedError).toBe('D');
    expect(reducer(failed, { type: 'scan-done', letter: 'C', scanId: 1 }).savedError).toBe('D');
    expect(reducer(failed, { type: 'scan-done', letter: 'D', scanId: 1 }).savedError).toBeNull();
  });

  it('la unidad virtual de la nube no sale entre los discos', async () => {
    const [disk] = await createMockIpc().api.listDrives();
    const drives = [disk!, { ...disk!, letter: 'G', cloud: 'google_drive' as const }];
    const next = reducer(INITIAL_STATE, { type: 'drives-loaded', drives });
    expect(next.drives).toEqual({ status: 'ready', drives: [disk] });
  });

  it('una simulación no aparta nada', () => {
    const report: CleanReportDto = {
      plan_id: 'p',
      dry_run: true,
      items: [
        {
          id: 0,
          rule_id: 'r',
          path: 'C:\\x',
          size_on_disk: 1,
          action: 'recycle',
          result: 'dry_run',
        },
      ],
      cancelled: false,
      lock_was_abandoned: false,
      log_errors: 0,
      freed_bytes: 0,
      moved_to_recycle_bin_bytes: 0,
    };
    const c = { id: 7, rule_id: 'r', path: 'C:\\x' } as CandidateDto;
    expect(cleanedCandidateIds([c], report)).toEqual([]);
    expect(cleanedCandidateIds([c], { ...report, dry_run: false })).toEqual([]);
    const done = {
      ...report,
      dry_run: false,
      items: [{ ...report.items[0]!, result: 'moved_to_recycle_bin' }],
    };
    expect(cleanedCandidateIds([c], done)).toEqual([7]);
    // Lo omitido (en uso) sigue ofreciéndose.
    const skipped = { ...done, items: [{ ...done.items[0]!, result: 'skipped', detail: 'InUse' }] };
    expect(cleanedCandidateIds([c], skipped)).toEqual([]);
  });

  it('el estado acumula lo limpiado del mismo análisis y lo olvida con uno nuevo', () => {
    const base = { ...INITIAL_STATE, drive: 'C', scanId: 3, picked: [1, 2, 5] };
    const once = reducer(base, { type: 'cleaned', scanId: 3, ids: [1], bytes: 10 });
    const twice = reducer(once, { type: 'cleaned', scanId: 3, ids: [2], bytes: 5 });
    expect(twice.cleaned).toEqual({ scanId: 3, ids: [1, 2], bytes: 15 });
    expect(twice.picked).toEqual([5]);
    // Un informe de otro análisis no toca el actual.
    expect(reducer(twice, { type: 'cleaned', scanId: 9, ids: [5], bytes: 1 })).toBe(twice);
    const rescanned = reducer(twice, { type: 'scan-done', letter: 'C', scanId: 4 });
    expect(rescanned.cleaned).toBeNull();
  });
});

describe('aviso de cachés de shaders', () => {
  async function review(tweak: (p: PreviewDto) => void) {
    const mock = createMockIpc();
    const { scan_id } = await mock.api.startScan('C');
    await Promise.resolve();
    const page = await mock.api.getRecommendations(scan_id, 0, 50);
    const candidates = new Map<number, CandidateDto>(page.items.map((c) => [c.id, c]));
    const ids = page.items
      .filter((c) => c.actionability.kind === 'executable' && c.preselected)
      .map((c) => c.id);
    const preview = await mock.api.buildPreview(scan_id, ids);
    tweak(preview);
    render(
      <I18nProvider initial="es">
        <ReviewScreen
          api={mock.api}
          preview={preview}
          scanId={scan_id}
          candidates={candidates}
          drive={null}
          onBack={() => undefined}
          onDone={() => undefined}
        />
      </I18nProvider>,
    );
  }

  it('sin cachés de shaders no hay aviso', async () => {
    await review(() => undefined);
    expect(screen.queryByText(/cachés de shaders/)).toBeNull();
  });

  it('con una caché de shaders, la revisión avisa de que la próxima carga de los juegos será lenta', async () => {
    await review((p) => {
      p.items[0]!.rule_id = 'nvidia-dxcache';
    });
    const panel = screen.getByRole('complementary', { name: 'Se limpiarán' });
    expect(within(panel).getByRole('note').textContent).toMatch(/puede tardar varios minutos/);
  });
});
