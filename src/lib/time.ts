/** Minutos desde medianoche de lo escrito («8», «830», «8:30», «08.30»), o `null`. */
export function readTime(text: string): number | null {
  const match = /^(\d{1,2})(?:[:.h ]?(\d{2}))?$/.exec(text.trim());
  if (match === null) return null;
  const hour = Number(match[1]);
  const minute = Number(match[2] ?? 0);
  return hour < 24 && minute < 60 ? hour * 60 + minute : null;
}
