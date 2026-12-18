import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';

import { I18nProvider } from '../i18n';
import { readTime } from '../lib/time';
import { TimeField } from './TimeField';

function Held({ start = '12:00' }: { start?: string }) {
  const [value, setValue] = useState(start);
  return (
    <I18nProvider initial="es">
      <TimeField label="Hora" value={value} onChange={setValue} />
    </I18nProvider>
  );
}
const field = () => screen.getByLabelText<HTMLInputElement>('Hora', { selector: 'input' });

describe('selector de hora (0.4.2)', () => {
  it('entiende lo que se suele escribir y rechaza lo imposible', () => {
    expect(['8', '830', '8:30', '08.30', '23:59', '0:00'].map(readTime)).toEqual([
      480, 510, 510, 510, 1439, 0,
    ]);
    expect(['', '24:00', '12:60', 'a', '1:2', '12:345'].map(readTime)).toEqual(Array(6).fill(null));
  });

  it('al salir del campo deja la hora como HH:MM, y lo que no entiende lo respeta', async () => {
    const user = userEvent.setup();
    render(<Held />);
    await user.clear(field());
    await user.type(field(), '830');
    await user.tab();
    expect(field().value).toBe('08:30');
    await user.clear(field());
    await user.type(field(), '99');
    await user.tab();
    expect(field().value).toBe('99');
  });

  it('las flechas mueven cinco minutos y dan la vuelta a medianoche', async () => {
    const user = userEvent.setup();
    render(<Held start="23:55" />);
    await user.click(field());
    await user.keyboard('{ArrowUp}');
    expect(field().value).toBe('00:00');
    await user.keyboard('{ArrowDown}{ArrowDown}');
    expect(field().value).toBe('23:50');
  });

  it('en el panel se elige hora y minutos; se cierra solo y con Escape', async () => {
    const user = userEvent.setup();
    render(<Held />);
    const toggle = screen.getByRole('button', { name: 'Elegir la hora en un panel' });
    await user.click(toggle);
    const hours = screen.getByRole('group', { name: 'Hora' });
    expect(document.activeElement).toBe(within(hours).getByRole('button', { name: '12' }));
    await user.click(within(hours).getByRole('button', { name: '07' }));
    expect(field().value).toBe('07:00');
    await user.click(
      within(screen.getByRole('group', { name: 'Minutos' })).getByRole('button', { name: '45' }),
    );
    expect(field().value).toBe('07:45');
    expect(screen.queryByRole('group', { name: 'Minutos' })).toBeNull();
    expect(document.activeElement).toBe(toggle);
    await user.click(toggle);
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('group', { name: 'Hora' })).toBeNull();
  });
});
