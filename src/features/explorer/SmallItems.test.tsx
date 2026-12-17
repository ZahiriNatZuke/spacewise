import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { I18nProvider } from '../../i18n';
import { SmallItems } from './SmallItems';

const show = (items: Parameters<typeof SmallItems>[0]['items'], onBack = vi.fn()) => {
  render(
    <I18nProvider initial="es">
      <SmallItems folder="Users" items={items} sizeMode="disk" onBack={onBack} onOpen={vi.fn()} />
    </I18nProvider>,
  );
  return onBack;
};

describe('lista de pequeños (0.4.1)', () => {
  it('mientras se leen, se ve que carga', () => {
    show(null);
    const loading = screen.getByText('Leyendo los elementos pequeños…');
    expect(loading.closest('[aria-busy="true"]')).not.toBeNull();
  });

  it('Escape vuelve al mapa, salvo que haya un diálogo encima', () => {
    const onBack = show([]);
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    document.body.append(dialog);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onBack).not.toHaveBeenCalled();
    dialog.remove();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onBack).toHaveBeenCalledTimes(1);
  });
});
