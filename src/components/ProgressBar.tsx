/**
 * Barra de progreso: el relleno crece con suavidad y una luz recorre solo lo ya completado, en su
 * mismo color. Sin avance todavía, la luz recorre la barra vacía: siempre hay un único efecto y se
 * ve que trabaja aunque el paso tarde (0.5).
 */
export function ProgressBar({
  label,
  done,
  total,
}: {
  label: string;
  done: number;
  total: number;
}) {
  const part = total > 0 ? Math.min(1, Math.max(0, done / total)) : 0;
  return (
    <div
      className="progress-bar"
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={done}
      data-empty={part === 0 || undefined}
    >
      <i style={{ inlineSize: `${part === 0 ? 100 : part * 100}%` }} />
    </div>
  );
}
