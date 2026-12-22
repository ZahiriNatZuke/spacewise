import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { CHAPTERS } from '../src/features/tour/script';
import { LANGUAGES } from '../src/i18n/languages';
import { openApp, scanDriveC } from './helpers';
import { frames, size, SIZES } from './sizes';

const START = [1100, 720] as const;

const STEPS = CHAPTERS.flatMap((chapter) =>
  chapter.steps.map((step, index) => ({
    ...step,
    chapter: chapter.id,
    where: `${index + 1}/${chapter.steps.length}`,
  })),
);

/** What is wrong with the open step, in words; empty when the focus and the message are right. */
async function problems(page: Page, anchor: string): Promise<string[]> {
  return page.evaluate((name) => {
    const out: string[] = [];
    const active = document.querySelector('.driver-active-element');
    const popover = document.querySelector('.driver-popover');
    const shade = document.querySelector<SVGPathElement>('.driver-overlay path');
    if (active === null || popover === null || shade === null) return ['no step on screen'];
    if (active.getAttribute('data-tour') !== name) {
      out.push(`focus on ${active.getAttribute('data-tour')}`);
    }
    if (document.querySelectorAll('.driver-popover').length !== 1) out.push('two messages');
    const box = active.getBoundingClientRect();
    const view = { w: window.innerWidth, h: window.innerHeight };
    // The hole of the shade is its second subpath: the element with 6 px around it.
    const hole = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    hole.setAttribute('d', shade.getAttribute('d')?.replace(/^.*?[Zz]\s*/s, '') ?? '');
    shade.parentElement?.append(hole);
    const cut = hole.getBBox();
    hole.remove();
    // What its panel cuts when it is scrolled is not lit either.
    const panel = active.closest('.content, .rail')?.getBoundingClientRect();
    const lit = {
      left: Math.max(box.left, panel?.left ?? 0),
      top: Math.max(box.top, panel?.top ?? 0),
      right: Math.min(box.right, panel?.right ?? view.w),
      bottom: Math.min(box.bottom, panel?.bottom ?? view.h),
    };
    const off = Math.max(
      Math.abs(cut.x + 6 - lit.left),
      Math.abs(cut.y + 6 - lit.top),
      Math.abs(cut.width - 12 - (lit.right - lit.left)),
      Math.abs(cut.height - 12 - (lit.bottom - lit.top)),
    );
    if (off > 7) out.push(`the hole is ${Math.round(off)} px off its element`);
    const seen =
      lit.right - lit.left >= Math.min(box.width, 24) &&
      lit.bottom - lit.top >= Math.min(box.height, 12);
    if (!seen) out.push('the element is out of sight');
    const tip = popover.getBoundingClientRect();
    if (tip.left < 0 || tip.top < 0 || tip.right > view.w + 0.5 || tip.bottom > view.h + 0.5) {
      out.push(`the message leaves the window: ${JSON.stringify(tip)}`);
    }
    const over =
      Math.min(tip.right, box.right) - Math.max(tip.left, box.left) > 1 &&
      Math.min(tip.bottom, box.bottom) - Math.max(tip.top, box.top) > 1;
    // Only over an element that leaves no room on any side, wherever its panel is scrolled.
    const gap = 18;
    const big =
      Math.max(box.left, view.w - box.right) < tip.width + gap &&
      view.h - 32 - box.height < tip.height + gap;
    if (over && !big) out.push('the message covers its element');
    for (const inside of popover.querySelectorAll('h1, header, div, button, span')) {
      if (inside.scrollWidth > inside.clientWidth + 1 && inside.clientWidth > 0) {
        const { overflow } = getComputedStyle(inside);
        if (overflow === 'hidden') out.push(`cut text: ${inside.textContent}`);
      }
    }
    return out;
  }, anchor);
}

async function settled(page: Page, anchor: string): Promise<string[]> {
  let found = await problems(page, anchor);
  for (let i = 0; i < 25 && found.length > 0; i += 1) {
    await frames(page);
    found = await problems(page, anchor);
  }
  return found;
}

/** Waits for a step; a step that was skipped makes the next one come too early and fails here. */
async function arrive(page: Page, at: number) {
  const step = STEPS[at]!;
  await expect(page.locator('.driver-popover')).toHaveAttribute('data-step', step.where);
  await expect(page.locator(`.driver-active-element[data-tour="${step.anchor}"]`)).toBeAttached();
}

async function startFromHelp(page: Page) {
  await page.keyboard.press('F1');
  await page.locator('.help-foot button').first().click();
}

for (const [lang, chapters] of LANGUAGES.flatMap(({ code }) =>
  [CHAPTERS.slice(0, 5), CHAPTERS.slice(5)].map((half) => [code, half] as const),
)) {
  test(`${lang}, from «${chapters[0]!.id}»: every step points at its element and shows its message at every size`, async ({
    page,
  }) => {
    await page.setViewportSize(size(START));
    await openApp(page, { lang });
    await startFromHelp(page);
    const first = STEPS.findIndex((step) => step.chapter === chapters[0]!.id);
    for (let skipped = 0; STEPS[first]!.chapter !== STEPS[skipped]!.chapter;) {
      await arrive(page, skipped);
      await page.locator('.tour-skip').click();
      const from = STEPS[skipped]!.chapter;
      skipped += STEPS.filter((step) => step.chapter === from).length;
    }
    const wrong: string[] = [];
    const mine = STEPS.filter((step) => chapters.some((c) => c.id === step.chapter));
    for (const [index, step] of mine.entries()) {
      await arrive(page, first + index);
      for (const dims of [...SIZES, START]) {
        await page.setViewportSize(size(dims));
        await frames(page);
        for (const problem of await settled(page, step.anchor)) {
          wrong.push(`${step.chapter} ${step.where} ${step.anchor} ${dims.join('x')}: ${problem}`);
        }
      }
      if (index < mine.length - 1) await page.locator('.driver-popover-next-btn').click();
    }
    expect(wrong).toEqual([]);
  });
}

for (const dims of [SIZES[0], SIZES[2], SIZES[5]]) {
  test(`at ${dims.join('x')} the tour is completed by clicking each element`, async ({ page }) => {
    await page.setViewportSize(size(dims));
    await openApp(page, { lang: 'es' });
    await scanDriveC(page, 'es');
    const before = await page.evaluate(() => JSON.stringify(window.localStorage));
    await page.locator('.rail-view').nth(4).click();
    await startFromHelp(page);
    // The starting screen asks for its own data as it opens: from here on, nothing more.
    await arrive(page, 0);
    const calls = await page.evaluate(() => window.__mockCalls?.().length);
    const wrong: string[] = [];
    for (const [at, step] of STEPS.entries()) {
      await arrive(page, at);
      for (const problem of await settled(page, step.anchor)) {
        wrong.push(`${step.chapter} ${step.where} ${step.anchor}: ${problem}`);
      }
      if (step.act === 'press') {
        await page.locator('.driver-active-element').click({ timeout: 5000 });
      } else {
        // It is only explained: it does not react to a click.
        await page.locator('.driver-active-element').dispatchEvent('click');
        await expect(page.locator('.driver-popover')).toHaveAttribute('data-step', step.where);
        await page.locator('.driver-popover-next-btn').click();
      }
    }
    await expect(page.locator('.driver-popover')).toHaveCount(0);
    expect(wrong).toEqual([]);
    // The real app: same screen, same storage, and its engine was not called.
    expect(await page.evaluate(() => window.__mockCalls?.().length)).toBe(calls);
    expect(await page.evaluate(() => JSON.stringify(window.localStorage))).toBe(before);
    await expect(page.locator('.rail-view[aria-current="page"]')).toHaveCount(1);
    await expect(page.locator('.rail-view').nth(4)).toHaveAttribute('aria-current', 'page');
    // With its scan still there.
    await page.locator('.rail-view').first().click();
    await expect(page.locator('[data-tour="summary-free"]')).toBeVisible();
  });
}

test('the whole tour is done with the keyboard, on «Next» and on the element itself', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  await startFromHelp(page);
  for (const [index, step] of STEPS.entries()) {
    await arrive(page, index);
    await expect(page.locator('.driver-popover-next-btn')).toBeFocused();
    // Keys that do nothing here do not end it either.
    await page.keyboard.press('Shift');
    await page.keyboard.press('ArrowDown');
    if (step.act === 'press' && index % 2 === 0) {
      // The element comes right before the first button: one step back from «Next» at most.
      for (let i = 0; i < 6; i += 1) {
        const there = await page.evaluate(() =>
          document.querySelector('.driver-active-element')?.contains(document.activeElement),
        );
        if (there === true) break;
        await page.keyboard.press('Shift+Tab');
      }
      const box = page.locator('input:focus, select:focus');
      if ((await box.count()) > 0 || (await page.locator('.driver-popover :focus').count()) > 0) {
        await page.locator('.driver-popover-next-btn').focus();
      }
    }
    await page.keyboard.press('Enter');
  }
  await expect(page.locator('.driver-popover')).toHaveCount(0);
  await expect(page.locator('.titlebar-example')).toHaveCount(0);
});

test('Escape leaves the tour, «back» repeats a step and the keyboard stays inside', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  await startFromHelp(page);
  await arrive(page, 0);
  await page.locator('.driver-popover-next-btn').click();
  await arrive(page, 1);
  await page.locator('.driver-popover-prev-btn').click();
  await arrive(page, 0);
  for (let i = 0; i < 8; i += 1) {
    await page.keyboard.press('Tab');
    expect(
      await page.evaluate(
        () => document.activeElement?.closest('.driver-popover, .driver-active-element') !== null,
      ),
    ).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(page.locator('.driver-popover')).toHaveCount(0);
  await expect(page.locator('.titlebar-example')).toHaveCount(0);
});

test('after the tour the figures of another day are still there', async ({ page }) => {
  await page.addInitScript(() =>
    window.localStorage.setItem(
      'spacewise.lastScan.C',
      JSON.stringify({
        version: 2,
        letter: 'C',
        finishedAtMs: Date.now() - 3 * 86_400_000,
        elapsedMs: 1000,
        files: 1234,
        sizeMode: 'disk',
        segments: [{ key: 'other', bytes: 1000, fraction: 1 }],
        freeableBytes: 5_000_000_000,
        cleanedBytes: 0,
      }),
    ),
  );
  await openApp(page, { lang: 'es' });
  const main = page.locator('#contenido');
  await expect(main).toContainText('GB');
  const before = await main.innerText();
  await startFromHelp(page);
  await arrive(page, 0);
  await page.keyboard.press('Escape');
  await expect(page.locator('.titlebar-example')).toHaveCount(0);
  // Behind the tour the app has no width: the labels of the bar come back once it is measured.
  await expect.poll(() => main.innerText()).toBe(before);
});

for (const scheme of ['light', 'dark'] as const) {
  test(`${scheme}: a step passes axe`, async ({ page }) => {
    await openApp(page, { lang: 'es', scheme });
    await startFromHelp(page);
    await arrive(page, 0);
    const result = await new AxeBuilder({ page }).include('.driver-popover').analyze();
    expect(result.violations.map((v) => `${v.id}: ${v.nodes[0]?.html}`)).toEqual([]);
  });
}
