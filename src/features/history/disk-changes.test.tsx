import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../../app/App';
import { I18nProvider } from '../../i18n';
import { createMockIpc, mockHistory } from '../../ipc/mock';
import type { IpcApi, SavedEvent, ScanHistoryDto } from '../../ipc/types';
import { DiskChanges } from './DiskChanges';

const TITLE = { name: 'Qué ha cambiado' };
const LAST = mockHistory().volumes[0]!.points.at(-1)!.taken_at_ms;

function setup(answer: ScanHistoryDto | 'fail', { analyzedAt = LAST, mapId = 7 } = {}) {
  let history = answer;
  let notify: (event: SavedEvent) => void = () => undefined;
  const onOpenFolder = vi.fn();
  const api: IpcApi = {
    ...createMockIpc().api,
    getScanHistory: () =>
      history === 'fail' ? Promise.reject(new Error('no')) : Promise.resolve(history),
    onScanSaved: (handler) => {
      notify = handler;
      return Promise.resolve(() => undefined);
    },
  };
  const view = (map: number) => (
    <I18nProvider initial="es">
      <DiskChanges
        api={api}
        letter="C"
        analyzedAt={analyzedAt}
        mapId={map}
        onOpenFolder={onOpenFolder}
      />
    </I18nProvider>
  );
  const { rerender } = render(view(mapId));
  return {
    user: userEvent.setup(),
    onOpenFolder,
    setHistory: (next: ScanHistoryDto) => (history = next),
    saved: () => act(async () => notify({ scan_id: 7 })),
    showMap: (map: number) => rerender(view(map)),
  };
}

/** El historial de prueba con C: en memoria como análisis 7 y una carpeta aún en su sitio. */
function linked(): ScanHistoryDto {
  const history = mockHistory();
  const c = history.volumes[0]!;
  c.scan_id = 7;
  c.growth!.grew[1]!.nodes = [2, 30, 31];
  return history;
}

describe('Qué ha cambiado en el disco (REQ-025)', () => {
  it('enseña lo que creció y menguó solo en ese disco, y desde cuándo, con la hora', async () => {
    setup(mockHistory());
    const block = await screen.findByRole('region', TITLE);
    const rows = within(block).getAllByRole('listitem');
    expect(rows).toHaveLength(5);
    expect(rows[0]?.textContent).toContain('C:\\Juegos\\carpeta-00');
    expect(rows[0]?.textContent).toContain('+11 GB');
    expect(rows[3]?.textContent).toContain('−4 GB');
    expect(block.textContent).toMatch(/Desde el análisis del .*2026.*\d{1,2}:\d{2}/);
    expect(block.textContent).not.toContain('Fotos');
    // Sin ese análisis en memoria no hay a dónde ir, ni se sabe qué sigue existiendo.
    expect(within(block).queryAllByRole('button')).toHaveLength(0);
    expect(block.textContent).not.toContain('ya no existe');
  });

  it('una carpeta que sigue en el análisis cargado lleva al mapa; la que no, lo dice', async () => {
    const { user, onOpenFolder } = setup(linked());
    const block = await screen.findByRole('region', TITLE);
    const links = within(block).getAllByRole('button');
    expect(links.map((b) => b.textContent)).toEqual(['C:\\Users\\usuario\\carpeta-00']);
    expect(within(block).getAllByText(/ya no existe/)).toHaveLength(4);
    await user.click(links[0]!);
    expect(onOpenFolder).toHaveBeenCalledWith({
      scanId: 7,
      letter: 'C',
      folders: [
        { id: 2, name: 'Users' },
        { id: 30, name: 'usuario' },
        { id: 31, name: 'carpeta-00' },
      ],
    });
  });

  it('los enlaces de otro análisis no se ofrecen, y al cargarse el suyo aparecen', async () => {
    const { setHistory, showMap } = setup(mockHistory(), { mapId: 8 });
    const block = await screen.findByRole('region', TITLE);
    expect(within(block).queryAllByRole('button')).toHaveLength(0);
    setHistory(linked());
    showMap(7);
    expect(await within(block).findAllByRole('button')).toHaveLength(1);
  });

  it('relee al quedar a la escucha: lo guardado mientras tanto no avisó', async () => {
    const after = mockHistory();
    after.volumes[0]!.points.at(-1)!.taken_at_ms = LAST + 5000;
    const answers = [mockHistory(), after];
    const api: IpcApi = {
      ...createMockIpc().api,
      getScanHistory: () => Promise.resolve(answers.shift() ?? after),
      onScanSaved: () => Promise.resolve(() => undefined),
    };
    render(
      <I18nProvider initial="es">
        <DiskChanges api={api} letter="C" analyzedAt={LAST + 5000} mapId={7} />
      </I18nProvider>,
    );
    expect(await screen.findByRole('region', TITLE)).toBeTruthy();
  });

  it('no enseña la comparación de antes mientras el análisis nuevo se guarda', async () => {
    const before = mockHistory();
    const { setHistory, saved } = setup(before, { analyzedAt: LAST + 5000 });
    await act(async () => undefined);
    expect(screen.queryByRole('region', TITLE)).toBeNull();
    const after = mockHistory();
    after.volumes[0]!.points.at(-1)!.taken_at_ms = LAST + 5000;
    setHistory(after);
    await saved();
    expect(await screen.findByRole('region', TITLE)).toBeTruthy();
  });

  it('con un solo análisis avisa de que falta el segundo para comparar', async () => {
    const history = mockHistory();
    const c = history.volumes[0]!;
    c.points = c.points.slice(-1);
    delete c.growth;
    setup(history);
    expect(await screen.findByText(/segundo análisis/)).toBeTruthy();
  });

  it('dice que el historial guardado de ese disco no era válido', async () => {
    setup({ volumes: [{ letter: 'C', points: [], unreadable: true }] });
    const block = await screen.findByRole('region', TITLE);
    expect(within(block).getByRole('status').textContent).toContain('no era válido');
  });

  it('dice que nada cambió, y que no se pudo leer', async () => {
    const history = mockHistory();
    history.volumes[0]!.growth!.grew = [];
    history.volumes[0]!.growth!.shrank = [];
    setup(history);
    expect(await screen.findByText(/Ninguna carpeta cambió/)).toBeTruthy();
    setup('fail');
    expect(await screen.findByText('No se pudieron leer los análisis guardados.')).toBeTruthy();
  });
});

describe('Resumen enseña qué ha cambiado', () => {
  beforeEach(() => {
    vi.stubGlobal('matchMedia', () => ({
      matches: false,
      media: '',
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));
  });

  it('aparece al acabar el análisis y una carpeta abre el mapa en ella', async () => {
    const user = userEvent.setup();
    const mock = createMockIpc({ autoFinishScan: false });
    render(<App api={mock.api} language="es" />);
    await user.click(await screen.findByRole('button', { name: /\(C:\)/ }));
    expect(screen.queryByRole('region', TITLE)).toBeNull();
    await user.click(await screen.findByRole('button', { name: 'Analizar ahora' }));
    await act(async () => mock.controls.finishScan());
    const block = await screen.findByRole('region', TITLE);
    await user.click(within(block).getAllByRole('button')[0]!);
    expect(await screen.findByRole('button', { name: /Subir un nivel/ })).toBeTruthy();
  });

  it('sale al abrir la app con el análisis guardado de otro día, sin analizar', async () => {
    const user = userEvent.setup();
    const mock = createMockIpc();
    mock.controls.setSavedScan('C', LAST);
    render(<App api={mock.api} language="es" />);
    await user.click(await screen.findByRole('button', { name: /\(C:\)/ }));
    const block = await screen.findByRole('region', TITLE);
    expect(within(block).getAllByRole('listitem')).toHaveLength(5);
  });

  it('en los datos de ejemplo del recorrido solo falta la carpeta que quedó a cero', async () => {
    const { api } = createMockIpc({ example: true });
    await api.startScan('C');
    await act(async () => new Promise((resolve) => setTimeout(resolve, 0)));
    const c = (await api.getScanHistory()).volumes[0]!;
    for (const folder of [...c.growth!.grew, ...c.growth!.shrank]) {
      expect([folder.path, folder.nodes !== undefined]).toEqual([folder.path, folder.after > 0]);
    }
  });
});
