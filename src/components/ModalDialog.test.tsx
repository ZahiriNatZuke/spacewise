// Keyboard of the modal dialog (audit-0-8-1: REQ-044).
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { ModalDialog } from './ModalDialog';

const tab = (shift = false) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Tab', shiftKey: shift });
const escape = () => fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });

function Dialog({ onDismiss, working = false }: { onDismiss: () => void; working?: boolean }) {
  return (
    <ModalDialog
      title="Title"
      onDismiss={onDismiss}
      actions={
        <>
          <button type="button" disabled={working}>
            first
          </button>
          <button type="button" disabled={working}>
            last
          </button>
        </>
      }
    >
      <p>text</p>
    </ModalDialog>
  );
}

const button = (name: string) => screen.getByRole('button', { name });

describe('ModalDialog with the focus on body', () => {
  it('Escape still closes it', () => {
    const close = vi.fn();
    render(<Dialog onDismiss={close} />);
    button('first').blur();
    expect(document.activeElement).toBe(document.body);
    escape();
    expect(close).toHaveBeenCalledOnce();
  });

  it('Tab brings the focus back inside, in either direction', () => {
    render(<Dialog onDismiss={() => undefined} />);
    button('first').blur();
    tab();
    expect(document.activeElement).toBe(button('first'));
    button('first').blur();
    tab(true);
    expect(document.activeElement).toBe(button('last'));
  });

  it('the box takes the focus when the focused button is disabled', () => {
    const { rerender } = render(<Dialog onDismiss={() => undefined} />);
    rerender(<Dialog onDismiss={() => undefined} working />);
    expect(document.activeElement).toBe(screen.getByRole('dialog'));
  });

  it('only the dialog on top answers', () => {
    const under = vi.fn();
    const over = vi.fn();
    render(
      <>
        <Dialog onDismiss={under} />
        <Dialog onDismiss={over} />
      </>,
    );
    escape();
    expect(over).toHaveBeenCalledOnce();
    expect(under).not.toHaveBeenCalled();
  });

  it('a dialog of the hidden stage does not take the keys from the one in sight', () => {
    const seen = vi.fn();
    const hidden = vi.fn();
    render(
      <>
        <Dialog onDismiss={seen} />
        <div hidden>
          <Dialog onDismiss={hidden} />
        </div>
      </>,
    );
    escape();
    expect(seen).toHaveBeenCalledOnce();
    expect(hidden).not.toHaveBeenCalled();
  });

  it('leaves the keys of the guided tour alone', () => {
    const close = vi.fn();
    render(
      <>
        <Dialog onDismiss={close} />
        <div className="driver-popover">
          <button type="button">next</button>
        </div>
      </>,
    );
    button('next').focus();
    expect(tab()).toBe(true);
    expect(document.activeElement).toBe(button('next'));
  });
});
