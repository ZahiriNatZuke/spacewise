// Reading the drives again (audit-0-8-1: REQ-025, REQ-037).
import { act, render, waitFor } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { createMockIpc } from '../ipc/mock';
import type { DriveDto, IpcApi } from '../ipc/types';
import { AppProvider, INITIAL_STATE, reducer, useApp, type AppState } from './state';

const usb = (over: Partial<DriveDto> = {}): DriveDto => ({
  letter: 'E',
  root: 'E:\\',
  class: 'removable',
  recycle_bin: false,
  scannable: true,
  total_bytes: 64,
  free_bytes: 10,
  label: 'ONE',
  ...over,
});

const disk = usb({ letter: 'C', root: 'C:\\', class: 'fixed', total_bytes: 500, label: 'Windows' });

/** `E:` analyzed and selected. */
function analyzed(): AppState {
  const loaded = reducer(INITIAL_STATE, { type: 'drives-loaded', drives: [usb(), disk] });
  return reducer(loaded, { type: 'scan-done', letter: 'E', scanId: 7 });
}

describe('a letter that now holds something else (REQ-037)', () => {
  it.each([
    ['gone', [disk]],
    ['another capacity', [usb({ total_bytes: 128 }), disk]],
    ['another label', [usb({ label: 'TWO' }), disk]],
  ] as const)('drops its analysis: %s', (_, drives) => {
    const before: AppState = { ...analyzed(), picked: [1], queued: [1] };
    const next = reducer(before, { type: 'drives-loaded', drives: [...drives] });
    expect(next.results).toEqual({});
    expect(next.analyzed).toEqual([]);
    expect(next.scanId).toBeNull();
    expect(next.scanStats).toBeNull();
    expect(next.picked).toBeNull();
    expect(next.queued).toEqual([]);
  });

  it('drops a saved analysis opened read only', () => {
    const before: AppState = {
      ...analyzed(),
      results: {},
      readOnly: { letter: 'E', scanId: 9, finishedAtMs: 1 },
      scanId: 9,
    };
    const next = reducer(before, {
      type: 'drives-loaded',
      drives: [usb({ label: 'TWO' }), disk],
    });
    expect(next.readOnly).toBeNull();
    expect(next.scanId).toBeNull();
  });

  it('keeps it when only the free space changed', () => {
    const before = analyzed();
    const next = reducer(before, {
      type: 'drives-loaded',
      drives: [usb({ free_bytes: 3 }), disk],
    });
    expect(next.results).toEqual(before.results);
    expect(next.scanId).toBe(7);
  });
});

describe('coming back to the window (REQ-025)', () => {
  it('does not read the drives again while a reading is pending', async () => {
    const mock = createMockIpc();
    let reads = 0;
    let answer: () => void = () => undefined;
    const api: IpcApi = {
      ...mock.api,
      listDrives: () => {
        reads += 1;
        return new Promise((resolve) => (answer = () => resolve([disk])));
      },
    };
    let ready = false;
    function Probe() {
      ready = useApp().state.drives.status === 'ready';
      return null;
    }
    render(
      <AppProvider api={api}>
        <Probe />
      </AppProvider>,
    );
    const focus = () => act(() => void window.dispatchEvent(new Event('focus')));
    focus();
    expect(reads).toBe(1);
    await act(async () => {
      answer();
      await Promise.resolve();
    });
    await waitFor(() => expect(ready).toBe(true));
    focus();
    focus();
    expect(reads).toBe(2);
  });
});
