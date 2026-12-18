/**
 * Barra de progreso (0.4.2): el relleno crece con suavidad y un destello la recorre entera mientras
 * se trabaja, también cuando el paso actual tarda y la cifra no se mueve.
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
    >
      <i style={{ transform: `scaleX(${part})` }} />
    </div>
  );
}
