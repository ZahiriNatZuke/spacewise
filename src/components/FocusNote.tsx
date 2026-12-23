import { useId, type ComponentPropsWithRef } from 'react';

/**
 * A note that takes the focus when the control that led to it is gone (a removed row, a finished
 * action). `status` and `alert` get no name from their text, and a focusable element without a
 * name is read as nothing by Narrator: the note names itself with its own text.
 */
export function FocusNote({
  role = 'status',
  ...rest
}: Omit<ComponentPropsWithRef<'p'>, 'role' | 'id' | 'tabIndex'> & { role?: 'status' | 'alert' }) {
  const id = useId();
  return <p {...rest} id={id} role={role} aria-labelledby={id} tabIndex={-1} />;
}
