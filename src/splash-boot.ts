// First script of the page (a file of its own: the CSP only allows `script-src 'self'`). Has no
// imports so it is ready before React. Once the inline splash has really been painted (double
// requestAnimationFrame) it records the moment and asks Rust to show the window, which was created
// hidden: the first thing the user sees is the splash, never a flat color.

declare global {
  interface Window {
    /** `performance.now()` at the moment the splash was painted; read by `dismissSplash`. */
    __splashPaintedAt?: number;
  }
}

type Internals = { invoke: (command: string) => Promise<unknown> };

requestAnimationFrame(() => {
  requestAnimationFrame(() => {
    window.__splashPaintedAt = performance.now();
    const internals = (window as unknown as { __TAURI_INTERNALS__?: Internals })
      .__TAURI_INTERNALS__;
    // Outside Tauri (`pnpm dev` in a browser) there is no window to show. A failure is harmless:
    // Rust shows the window after its deadline anyway.
    internals?.invoke('splash_painted').catch(() => undefined);
  });
});

export {};
