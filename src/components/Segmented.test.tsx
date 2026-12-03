import { cleanup, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { Segmented } from './Segmented';

const OPTIONS = [
  { value: 'a', label: 'Alfa' },
  { value: 'b', label: 'Beta' },
] as const;

afterEach(cleanup);

describe('Segmented', () => {
  it('marca solo la opcion activa y avisa al elegir otra', async () => {
    const onChange = vi.fn();
    render(<Segmented label="Letra" value="a" options={OPTIONS} onChange={onChange} />);
    const group = screen.getByRole('group', { name: 'Letra' });
    expect(group.className).toContain('segmented');
    expect(screen.getByRole('button', { name: 'Alfa' }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: 'Beta' }).getAttribute('aria-pressed')).toBe('false');
    await userEvent.click(screen.getByRole('button', { name: 'Beta' }));
    expect(onChange).toHaveBeenCalledWith('b');
  });

  it('desactivado no deja elegir', async () => {
    const onChange = vi.fn();
    render(<Segmented label="Letra" value="a" options={OPTIONS} onChange={onChange} disabled />);
    await userEvent.click(screen.getByRole('button', { name: 'Beta' }));
    expect(onChange).not.toHaveBeenCalled();
  });
});
