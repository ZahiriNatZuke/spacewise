import { IpcError } from '../../ipc/types';
import { untrustedText } from '../../lib/untrusted-text';

/** Motivo legible de un fallo del IPC; el texto puede llevar rutas, así que se neutraliza. */
export function reasonOf(error: unknown): string {
  return untrustedText(error instanceof IpcError || error instanceof Error ? error.message : '');
}
