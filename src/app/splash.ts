/** Shortest time the splash stays visible, counted from the moment it was painted (ms). */
export const SPLASH_MIN_MS = 600;
/** Length of the fade-out; keep in step with `::view-transition-group(root)` in index.html. */
export const SPLASH_FADE_MS = 220;

/**
 * Fades the splash of `index.html` out and removes it from the DOM. The splash stays at least
 * `SPLASH_MIN_MS` from when it was painted (`splash-boot.ts`), so it reads as intentional even if
 * the app is ready sooner; then it fades with a view transition when the browser has one, else
 * with `opacity`. With reduced motion it disappears at once. Safe to call twice.
 */
export function dismissSplash(): void {
  const splash = document.getElementById('splash');
  if (splash === null || splash.dataset.leaving !== undefined) return;
  splash.dataset.leaving = '';
  const reduced =
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Without the boot script (tests, odd failures) the page start is the best guess.
  const paintedAt = window.__splashPaintedAt ?? 0;
  const wait = Math.max(0, SPLASH_MIN_MS - (performance.now() - paintedAt));
  setTimeout(() => {
    const remove = () => {
      splash.remove();
    };
    if (reduced) {
      remove();
    } else if (typeof document.startViewTransition === 'function') {
      document.startViewTransition(remove);
    } else {
      // `data-leaving` makes the CSS fade it (opacity 0); the node goes when the fade is over.
      splash.dataset.fading = '';
      setTimeout(remove, SPLASH_FADE_MS);
    }
  }, wait);
}
