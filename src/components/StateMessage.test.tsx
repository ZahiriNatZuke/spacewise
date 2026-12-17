import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { StateMessage } from './StateMessage';

describe('StateMessage', () => {
  it('en carga pinta la barra indeterminada y marca aria-busy', () => {
    const { container } = render(<StateMessage kind="loading" title="Cargando" />);
    expect(container.querySelector('.state')?.getAttribute('aria-busy')).toBe('true');
    expect(container.querySelector('.state-icon')).not.toBeNull();
    expect(container.querySelector('.loading-bar')).not.toBeNull();
  });

  it('vacío y error no llevan barra ni aria-busy', () => {
    for (const kind of ['empty', 'error'] as const) {
      const { container } = render(<StateMessage kind={kind} title="x" />);
      expect(container.querySelector('.loading-bar')).toBeNull();
      expect(container.querySelector('.state')?.hasAttribute('aria-busy')).toBe(false);
    }
  });
});
