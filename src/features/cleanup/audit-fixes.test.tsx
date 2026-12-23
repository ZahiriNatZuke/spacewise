// Fixes of the 0.8.1 review on the cleanup screens (audit-0-8-1).
import { act, render, renderHook, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { createMockIpc, type MockOptions } from '../../ipc/mock';
import type { DriveDto, IpcApi, PreviewSkippedDto } from '../../ipc/types';
import { useCleanup } from './useCleanup';

beforeEach(() => {
  window.localStorage.clear();
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    media: '',
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
});

async function open(
  options: MockOptions = {},
  overrides: (api: IpcApi) => Partial<IpcApi> = () => ({}),
) {
  const mock = createMockIpc(options);
  const api: IpcApi = { ...mock.api, ...overrides(mock.api) };
  const user = userEvent.setup();
  render(<App api={api} language="es" />);
  await user.click(await screen.findByRole('button', { name: /Analizar ahora/ }));
  await user.click(await screen.findByRole('button', { name: 'Elegir qué limpiar' }));
  await screen.findByRole('heading', { level: 2, name: 'Se vuelve a crear solo' });
  const count = (command: string) =>
    mock.controls.calls().filter((c) => c.command === command).length;
  return { ...mock, api, user, count };
}

const foot = () => document.querySelector<HTMLElement>('.clean-foot')!;

async function confirm(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('button', { name: 'Continuar' }));
  await screen.findByRole('heading', { level: 1, name: 'Esto es lo que se va a limpiar' });
}

/** Holds a promise until the test lets it go. */
function gate() {
  let waiting: Promise<void> | null = null;
  let pass: () => void = () => undefined;
  return {
    close: () => {
      waiting = new Promise((resolve) => (pass = resolve));
    },
    wait: () => waiting ?? Promise.resolve(),
    open: () =>
      act(async () => {
        waiting = null;
        pass();
        await new Promise((resolve) => setTimeout(resolve, 0));
      }),
  };
}

/** `cache-npm` needs a permission from the moment the flag is set: it shows in the confirmation. */
function askingForNpm(
  api: IpcApi,
  asks: () => boolean,
  hold: ReturnType<typeof gate>,
): Partial<IpcApi> {
  return {
    buildPreview: async (scan, ids) => {
      const preview = await api.buildPreview(scan, ids);
      for (const item of preview.items) {
        if (asks() && item.rule_id === 'cache-npm') item.command!.verification = 'unknown';
      }
      return preview;
    },
    confirmUnknownTool: () => hold.wait(),
  };
}

describe('a pending preparation (REQ-034)', () => {
  it('while a tool is being allowed, «Limpiar» does not start anything', async () => {
    const hold = gate();
    let asks = false;
    const env = await open({}, (api) => askingForNpm(api, () => asks, hold));
    await waitFor(() => expect(screen.queryByText(/^Comprobando/)).toBeNull());
    asks = true;
    await confirm(env.user);
    hold.close();
    await env.user.click(screen.getByRole('button', { name: /^Dar permiso a/ }));
    await env.user.click(within(foot()).getByRole('button', { name: /^Mover/ }));
    expect(env.count('run_cleanup')).toBe(0);
    await hold.open();
    expect(env.count('run_cleanup')).toBe(0);
    expect(screen.getByRole('heading', { level: 1, name: 'Esto es lo que se va a limpiar' }));
  });

  it('«Volver» while «Reintentar» prepares does not start a cleanup', async () => {
    const hold = gate();
    const env = await open({}, (api) => ({
      buildPreview: async (...args) => {
        const preview = await api.buildPreview(...args);
        await hold.wait();
        return preview;
      },
      runCleanup: async (...args) => {
        const report = await api.runCleanup(...args);
        report.items[0]!.result = 'skipped:in_use';
        return report;
      },
    }));
    await confirm(env.user);
    await env.user.click(within(foot()).getByRole('button', { name: 'Limpiar 2 elegidas' }));
    const retry = await screen.findByRole('button', { name: 'Reintentar lo que falló' });
    hold.close();
    await env.user.click(retry);
    await env.user.click(screen.getByRole('button', { name: 'Volver a Limpieza' }));
    await hold.open();
    expect(env.count('run_cleanup')).toBe(1);
    // And the list is usable again.
    expect(document.querySelector('.clean-body')!.hasAttribute('inert')).toBe(false);
  });
});

describe('starting a cleanup drops the pending preparation (REQ-034)', () => {
  it.each(['start', 'startAdmin'] as const)('%s', async (how) => {
    const { api } = createMockIpc();
    let answer: () => void = () => undefined;
    const dispatch = vi.fn();
    const slow: IpcApi = {
      ...api,
      buildPreview: () =>
        new Promise(
          (resolve) => (answer = () => resolve({ plan_id: '', items: [], total_bytes: 0 })),
        ),
      runCleanup: () => new Promise(() => undefined),
      runElevatedRules: () => new Promise(() => undefined),
    };
    const { result } = renderHook(() => useCleanup(slow, dispatch, vi.fn(), vi.fn(), () => 0));
    const drive = { letter: 'C' } as DriveDto;
    const input = { drive, scanId: 1, candidates: [], ids: [0] };
    act(() => result.current.prepare(input, 0));
    act(() => {
      if (how === 'startAdmin') result.current.startAdmin({ ...input, revision: 0 });
      else {
        result.current.start({
          ...input,
          revision: 0,
          permanent: [],
          preview: { plan_id: 'p', items: [], total_bytes: 0 },
          left: [],
          skipped: [],
        });
      }
    });
    await act(async () => {
      answer();
      await Promise.resolve();
    });
    expect(dispatch.mock.calls.map(([action]) => (action as { type: string }).type)).not.toContain(
      'plan-ready',
    );
  });
});

describe('the «more» button of the file list (REQ-039)', () => {
  it('is gone while the new query has not answered', async () => {
    const hold = gate();
    const env = await open({}, (api) => ({
      getPlanFiles: async (planId, itemId, query, offset, limit) => {
        if (query !== '') await hold.wait();
        const page = await api.getPlanFiles(planId, itemId, query, offset, limit);
        return { ...page, matched: page.matched + 300 };
      },
    }));
    await confirm(env.user);
    await env.user.click(screen.getAllByRole('button', { name: /^Ver archivos/ })[0]!);
    const dialog = await screen.findByRole('dialog');
    await within(dialog).findByRole('button', { name: /^Ver más/ });
    hold.close();
    await env.user.type(within(dialog).getByRole('searchbox'), 'bloque');
    await waitFor(() =>
      expect(within(dialog).queryByRole('button', { name: /^Ver más/ })).toBeNull(),
    );
    await hold.open();
    await within(dialog).findByRole('button', { name: /^Ver más/ });
  });
});

describe('candidates left out of the preview (REQ-001, REQ-008)', () => {
  const texts: Record<Exclude<PreviewSkippedDto['reason'], 'tool_not_found'>, RegExp> = {
    excluded_inside: /algo que excluiste/,
    protected_inside: /algo protegido/,
    missing: /[Yy]a no está/,
  };

  /** The preview without `cache-npm`, which comes back in `skipped` with `reason`. */
  function leaving(api: IpcApi, reason: PreviewSkippedDto['reason']): Partial<IpcApi> {
    return {
      buildPreview: async (scan, ids) => {
        const preview = await api.buildPreview(scan, ids);
        const out = preview.items.find((i) => i.rule_id === 'cache-npm');
        if (out === undefined) return preview;
        return {
          ...preview,
          items: preview.items.filter((i) => i !== out),
          skipped: [{ candidate_id: out.candidate_id, rule_id: out.rule_id, reason, tool: '' }],
        };
      },
    };
  }

  it.each(Object.keys(texts) as (keyof typeof texts)[])(
    'says why on the choose and confirm screens: %s',
    async (reason) => {
      const env = await open({}, (api) => leaving(api, reason));
      await waitFor(() =>
        expect(document.querySelector('.clean-row[data-rule="cache-npm"]')!.textContent).toMatch(
          texts[reason],
        ),
      );
      expect(
        screen.getByRole<HTMLInputElement>('checkbox', { name: /Caché de npm/ }).disabled,
      ).toBe(true);
      expect(document.body.textContent).not.toContain('no está instalado');
      // A candidate chosen before the check answered still reaches the confirmation.
      expect(env.count('run_cleanup')).toBe(0);
    },
  );

  it.each(Object.keys(texts) as (keyof typeof texts)[])(
    'says why in the confirmation, without a command to run by hand: %s',
    async (reason) => {
      let left = false;
      const env = await open({}, (api) => ({
        buildPreview: (scan, ids) =>
          left ? leaving(api, reason).buildPreview!(scan, ids) : api.buildPreview(scan, ids),
      }));
      await waitFor(() => expect(screen.queryByText(/^Comprobando/)).toBeNull());
      left = true;
      await confirm(env.user);
      const box = document.querySelector<HTMLElement>('.confirm-box[data-rule="cache-npm"]')!;
      expect(box.textContent).toMatch(texts[reason]);
      expect(box.textContent).not.toContain('No se encontró');
      expect(box.querySelector('details')).toBeNull();
    },
  );
});

describe('«Quitar» in the confirmation (REQ-045)', () => {
  it('leaves the focus on the next row, then on the title of the list', async () => {
    const env = await open();
    await confirm(env.user);
    const remove = () => screen.getAllByRole('button', { name: /^Quitar / });
    expect(remove().length).toBe(2);
    const second = remove()[1]!.getAttribute('aria-label');
    await env.user.click(remove()[0]!);
    await waitFor(() => expect(remove().length).toBe(1));
    await waitFor(() => expect(document.activeElement?.getAttribute('aria-label')).toBe(second));
    await env.user.click(remove()[0]!);
    await waitFor(() => expect(document.activeElement?.tagName).toBe('H1'));
  });
});

describe('buttons that confirm a deletion (REQ-052)', () => {
  it('«Borrar para siempre» and «Vaciar» are btn-danger', async () => {
    const env = await open({ permanentDeleteCandidate: true });
    await confirm(env.user);
    const chrome = document.querySelector<HTMLElement>('.confirm-row[data-rule="chrome-cache"]')!;
    await env.user.click(within(chrome).getByRole('button', { name: /^Detalles/ }));
    await env.user.click(within(chrome).getByRole('checkbox', { name: /Borrar para siempre/ }));
    await env.user.click(within(foot()).getByRole('button', { name: /borrado definitivo/ }));
    const forever = within(screen.getByRole('dialog')).getByRole('button', { name: 'Continuar' });
    expect(forever.className).toBe('btn-danger');
    await env.user.click(
      within(screen.getByRole('dialog')).getByRole('button', { name: 'Cancelar' }),
    );
    await env.user.click(screen.getByRole('button', { name: 'Volver a elegir' }));
    await env.user.click(await screen.findByRole('button', { name: 'Vaciar la Papelera…' }));
    const empty = within(await screen.findByRole('dialog')).getByRole('button', { name: 'Vaciar' });
    expect(empty.className).toBe('btn-danger');
  });
});
