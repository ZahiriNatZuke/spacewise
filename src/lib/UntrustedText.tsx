import { untrustedText } from './untrusted-text';

interface UntrustedTextProps {
  value: string;
  className?: string;
}

/** Pinta un nombre o ruta del disco como texto, aislado para que no reordene lo que lo rodea. */
export function UntrustedText({ value, className }: UntrustedTextProps) {
  return (
    <span className={className === undefined ? 'untrusted' : `untrusted ${className}`} dir="auto">
      {untrustedText(value)}
    </span>
  );
}
