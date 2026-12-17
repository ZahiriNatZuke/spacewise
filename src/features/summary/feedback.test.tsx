// Después de limpiar: espacio libre al día, lo limpiado deja de ofrecerse y el reparto avisa de que es
// de antes.
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { INITIAL_STATE, reducer } from '../../app/state';
import { createMockIpc } from '../../ipc/mock';
import type { CandidateDto, CleanReportDto } from '../../ipc/types';
import { cleanedCandidateIds } from '../cleanup/cleanup-model';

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
  await userEvent.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
  await screen.findByRole('button', { name: 'Elegir qué limpiar' });
  return mock;
}

const figures = () =>
  screen.getByRole('heading', { name: /^Se podrían liberar/ }).parentElement!.textContent;

/** Limpia lo que viene marcado y vuelve al Resumen. */
async function clean() {
  await userEvent.click(screen.getByRole('button', { name: 'Elegir qué limpiar' }));
  await userEvent.click(await screen.findByRole('button', { name: 'Continuar' }));
  await userEvent.click(await screen.findByRole('button', { name: /^Limpiar \d/ }));
  await waitFor(() =>
    expect(document.querySelector('.cleanup')!.getAttribute('data-step')).toBe('result'),
  );
  await userEvent.keyboard('{Alt>}1{/Alt}');
  await screen.findByRole('heading', { name: /^Se podrían liberar/ });
}

describe('después de limpiar', () => {
  it('se relee el espacio libre, lo limpiado sale de la cifra y se avisa de que el reparto es de antes', async () => {
    const { controls } = await scanned();
    const before = figures();
    const listed = () => controls.calls().filter((c) => c.command === 'list_drives').length;
    const listedBefore = listed();
    await clean();
    expect(listed()).toBeGreaterThan(listedBefore);
    expect(figures()).not.toBe(before);
    expect(screen.getByText(/^Ya limpiaste .+ desde este análisis/)).toBeTruthy();
  });

  it('al ir a otro disco y volver, lo limpiado sigue sin ofrecerse', async () => {
    await scanned();
    await clean();
    const after = figures();
    await userEvent.click(screen.getByRole('button', { name: /^D:|\(D:\)/ }));
    await waitFor(() =>
      expect(screen.queryByRole('heading', { name: /^Se podrían liberar/ })).toBeNull(),
    );
    await userEvent.click(screen.getAllByRole('button', { name: /\(C:\)/ })[0]!);
    expect(await screen.findByText(/^Ya limpiaste .+ desde este análisis/)).toBeTruthy();
    await waitFor(() => expect(figures()).toBe(after));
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
          bin_overflowed: false,
        },
      ],
      cancelled: false,
      lock_was_abandoned: false,
      log_errors: 0,
      freed_bytes: 0,
      moved_to_recycle_bin_bytes: 0,
      gain: { kind: 'none', bytes: 0, incomplete: false },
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
