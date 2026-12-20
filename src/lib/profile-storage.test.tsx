import { renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, expect, it } from 'vitest';

import { StageContext, type Stage } from '../app/stage';
import { useProfile } from './profile-storage';

const at = (stage: Stage) =>
  renderHook(useProfile, {
    wrapper: ({ children }: { children: ReactNode }) => (
      <StageContext.Provider value={stage}>{children}</StageContext.Provider>
    ),
  }).result.current;

afterEach(() => window.localStorage.clear());

it('the example of the tour neither reads nor writes what the app keeps', () => {
  at('live').set('drive', 'real');
  at('demo').set('drive', 'example');
  expect(at('demo').get('drive')).toBeNull();
  expect(at('live').get('drive')).toBe('real');
});

it('the real app keeps its profile while the example is in front', () => {
  at('away').set('drive', 'real');
  expect(at('away').get('drive')).toBe('real');
});
