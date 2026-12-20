import type { Page } from '@playwright/test';

/** Logical sizes of the window: small laptops at 150 and 200 %, ours by default, and big screens. */
export const SIZES = [
  [683, 384],
  [911, 512],
  [960, 640],
  [1100, 720],
  [1366, 768],
  [1920, 1080],
  [2560, 1440],
  [3440, 1440],
] as const;

export const size = ([width, height]: readonly [number, number]) => ({ width, height });

export const frames = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<void>((done) => {
        requestAnimationFrame(() =>
          requestAnimationFrame(() => requestAnimationFrame(() => done())),
        );
      }),
  );

/**
 * What does not fit inside `root`, in words: the window that scrolls, something wider than its
 * panel, a text cut without an ellipsis, or a control on top of another one.
 */
export function misfits(page: Page, root: string): Promise<string[]> {
  return page.evaluate((selector) => {
    const out: string[] = [];
    const doc = document.documentElement;
    if (doc.scrollHeight > window.innerHeight) out.push(`window height ${doc.scrollHeight}`);
    if (doc.scrollWidth > window.innerWidth) out.push(`window width ${doc.scrollWidth}`);
    const panel = document.querySelector<HTMLElement>(selector);
    if (panel === null) return [`no ${selector}`];
    const edge = panel.getBoundingClientRect();
    const name = (el: Element) =>
      `${el.tagName.toLowerCase()}.${el.getAttribute('class') ?? ''} «${(el.textContent ?? '').trim().slice(0, 40)}»`;
    const shown = [...panel.querySelectorAll<HTMLElement>('*')].filter((el) => {
      const box = el.getBoundingClientRect();
      return (
        box.width > 0 &&
        box.height > 0 &&
        el.closest('.visually-hidden, [data-hidden="true"], svg, [aria-hidden="true"], pre') ===
          null
      );
    });
    for (const el of shown) {
      const box = el.getBoundingClientRect();
      if (box.right > edge.right + 1 || box.left < edge.left - 1)
        out.push(`sticks out: ${name(el)}`);
      const style = getComputedStyle(el);
      const cut = el.scrollWidth > el.clientWidth + 1 && el.clientWidth > 0;
      if (cut && style.overflowX === 'hidden' && style.textOverflow !== 'ellipsis') {
        out.push(`cut: ${name(el)}`);
      }
      const button = el.matches('button, .segmented label');
      if (button && style.display !== 'inline' && el.scrollWidth > el.clientWidth + 2) {
        out.push(`text out of its button: ${name(el)}`);
      }
    }
    // The part of a control in sight: what its scrolling panels cut is under nothing.
    const seen = (el: Element) => {
      const box = el.getBoundingClientRect();
      const part = { left: box.left, top: box.top, right: box.right, bottom: box.bottom };
      for (let at = el.parentElement; at !== null; at = at.parentElement) {
        if (getComputedStyle(at).overflowY === 'visible') continue;
        const clip = at.getBoundingClientRect();
        part.left = Math.max(part.left, clip.left);
        part.top = Math.max(part.top, clip.top);
        part.right = Math.min(part.right, clip.right);
        part.bottom = Math.min(part.bottom, clip.bottom);
      }
      return part;
    };
    const controls = shown.filter((el) => el.matches('button, input, select, summary, a[href]'));
    for (const [i, a] of controls.entries()) {
      for (const b of controls.slice(i + 1)) {
        if (a.contains(b) || b.contains(a)) continue;
        // Fixed and sticky bars are over what scrolls below them.
        const floats = (el: Element) => {
          for (let at: Element | null = el; at !== null && at !== panel; at = at.parentElement) {
            if (['sticky', 'fixed'].includes(getComputedStyle(at).position)) return true;
          }
          return false;
        };
        const p = seen(a);
        const q = seen(b);
        const w = Math.min(p.right, q.right) - Math.max(p.left, q.left);
        const h = Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top);
        if (w > 2 && h > 2 && floats(a) === floats(b)) out.push(`overlap: ${name(a)} / ${name(b)}`);
      }
    }
    return [...new Set(out)].slice(0, 6);
  }, root);
}
