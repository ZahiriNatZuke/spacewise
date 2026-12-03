import './segmented.css';

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  /** Idioma propio de la etiqueta (el nombre de un idioma se escribe en ese idioma). */
  lang?: string;
}

interface SegmentedProps<T extends string> {
  value: T;
  options: readonly SegmentedOption<T>[];
  onChange: (value: T) => void;
  /** Nombre accesible del grupo, o id del rótulo que lo nombra. */
  label?: string;
  labelledBy?: string;
  disabled?: boolean;
  className?: string;
}

/**
 * Control segmentado de una sola elección (DESIGN.md): pista `track` y la pieza activa en
 * superficie. Nunca amarillo: el amarillo grúa es solo para la acción principal.
 */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
  labelledBy,
  disabled = false,
  className,
}: SegmentedProps<T>) {
  return (
    <div
      role="group"
      aria-label={label}
      aria-labelledby={labelledBy}
      className={className === undefined ? 'segmented' : `segmented ${className}`}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          lang={option.lang}
          aria-pressed={value === option.value}
          disabled={disabled}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}
