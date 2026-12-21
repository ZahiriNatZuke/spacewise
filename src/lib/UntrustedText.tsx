import { untrustedText } from './untrusted-text';

interface UntrustedTextProps {
  value: string;
  className?: string;
  /** Texto para copiar (una ruta): se puede seleccionar. El resto de la interfaz no (0.7.1). */
  selectable?: boolean;
}

/** Pinta un nombre o ruta del disco como texto, aislado para que no reordene lo que lo rodea. */
export function UntrustedText({ value, className, selectable = false }: UntrustedTextProps) {
  const classes = ['untrusted', className, selectable ? 'selectable' : undefined]
    .filter((c) => c !== undefined)
    .join(' ');
  return (
    <span className={classes} dir="auto">
      {untrustedText(value)}
    </span>
  );
}
