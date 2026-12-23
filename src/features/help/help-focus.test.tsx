// The help panel never hides the focused element (audit-0-8-1: REQ-050).
import { act, fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { AppProvider } from '../../app/state';
import { I18nProvider } from '../../i18n';
import { createMockIpc } from '../../ipc/mock';
import { HelpProvider, useHelp } from './help-context';
import { HelpPanel } from './HelpPanel';

function Opener() {
  const { open } = useHelp();
  return (
    <button type="button" onClick={() => open('index')}>
      open help
    </button>
  );
}

/** Where each element is in a window 1100 px wide: the panel takes the right 420 px. */
function at(element: Element, left: number, width: number, top = 100) {
  vi.spyOn(element, 'getBoundingClientRect').mockReturnValue(
    new DOMRect(left, top, width, 30),
  );
}

function setup() {
  const { api } = createMockIpc();
  render(
    <I18nProvider initial="es">
      <AppProvider api={api}>
        <HelpProvider>
          <Opener />
          <button type="button">clear</button>
          <button type="button">covered</button>
          <HelpPanel api={api} />
        </HelpProvider>
      </AppProvider>
    </I18nProvider>,
  );
  fireEvent.click(screen.getByRole('button', { name: 'open help' }));
  const panel = screen.getByRole('dialog');
  vi.spyOn(panel, 'getBoundingClientRect').mockReturnValue(new DOMRect(680, 32, 420, 700));
  const clear = screen.getByRole('button', { name: 'clear' });
  const covered = screen.getByRole('button', { name: 'covered' });
  at(clear, 240, 120);
  at(covered, 800, 120);
  return { clear, covered };
}

describe('focus under the help panel', () => {
  it('stays open while the focused element is in sight', () => {
    const { clear } = setup();
    act(() => clear.focus());
    expect(screen.queryByRole('dialog')).not.toBeNull();
  });

  it('closes when the focus goes under it, and leaves the focus there', () => {
    const { covered } = setup();
    act(() => covered.focus());
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(covered);
  });

  it('stays open for the title bar, which is above it', () => {
    const { covered } = setup();
    at(covered, 1000, 46, 0);
    act(() => covered.focus());
    expect(screen.queryByRole('dialog')).not.toBeNull();
  });
});
