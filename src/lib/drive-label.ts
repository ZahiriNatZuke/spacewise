/** Nombre de un disco como en el riel: `Etiqueta (X:)`, o `X:` si no tiene etiqueta. */
export function driveDisplayName(drive: { letter: string; label?: string | null }): string {
  return drive.label === undefined || drive.label === null || drive.label === ''
    ? `${drive.letter}:`
    : `${drive.label} (${drive.letter}:)`;
}
