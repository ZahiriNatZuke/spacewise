/** Shortest time the splash stays, so it never flashes (ms since the page started). */
export const SPLASH_MIN_MS = 300;
/** Length of the fade-out; keep in step with the `transition` of `#splash` in index.html. */
export const SPLASH_FADE_MS = 220;

/**
 * Fades the splash of `index.html` out and removes it from the DOM. Waits until the page has been
 * up for `SPLASH_MIN_MS`; with reduced motion it disappears at once. Safe to call twice.
 */
export function dismissSplash(): void {
  const splash = document.getElementById('splash');
  if (splash === null || splash.dataset.leaving !== undefined) return;
  splash.dataset.leaving = '';
  const reduced =
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const wait = Math.max(0, SPLASH_MIN_MS - performance.now());
  // `data-leaving` makes the CSS fade it (opacity 0); the node goes when the fade is over.
  setTimeout(
    () => {
      splash.remove();
    },
    wait + (reduced ? 0 : SPLASH_FADE_MS),
  );
}
