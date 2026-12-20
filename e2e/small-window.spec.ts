import { expect, test, type Page } from '@playwright/test';

import { LANGUAGES } from '../src/i18n/languages';
import { openApp } from './helpers';
import { frames, misfits, size, SIZES } from './sizes';

// 1366x768 at 200 % and 150 %, and the minimum of the window.
const SMALL = SIZES.slice(0, 3);

const nav = (page: Page, at: number) => page.locator('.rail-view').nth(at).click();
const tour = (page: Page, anchor: string) =>
  page.locator(`[data-tour="${anchor}"]:visible`).first().click();

/** Every screen of the app, one after the other; each one leaves the app ready for the next. */
const SCREENS: readonly (readonly [string, (page: Page) => Promise<void>])[] = [
  ['not scanned', (page) => tour(page, 'drive')],
  [
    'summary',
    async (page) => {
      await tour(page, 'scan');
      await page.locator('[data-tour="summary-free"]').waitFor();
    },
  ],
  ['summary menu', (page) => tour(page, 'scan-menu')],
  ['explorer', (page) => nav(page, 1)],
  [
    'cleanup',
    async (page) => {
      await nav(page, 2);
      await tour(page, 'clean-open');
    },
  ],
  [
    'review',
    async (page) => {
      await tour(page, 'clean-next');
      await tour(page, 'clean-details');
    },
  ],
  [
    'result',
    async (page) => {
      await tour(page, 'clean-go');
      const second = page.locator('[role="dialog"] .btn-danger, [role="alertdialog"] button');
      if ((await second.count()) > 0) await second.last().click();
      await page.locator('[data-tour="clean-bin"]').first().waitFor();
    },
  ],
  [
    'duplicates',
    async (page) => {
      await nav(page, 3);
      await tour(page, 'dup-search');
      await tour(page, 'dup-group');
    },
  ],
  [
    'history',
    async (page) => {
      await nav(page, 4);
      await tour(page, 'history-run');
    },
  ],
  ['settings', (page) => nav(page, 5)],
  ['about', (page) => nav(page, 6)],
];

for (const { code } of LANGUAGES) {
  for (const dims of SMALL) {
    test(`${code} at ${dims.join('x')}: nothing is cut or overlaps on any screen`, async ({
      page,
    }) => {
      await page.setViewportSize(size(dims));
      await openApp(page, { lang: code });
      const wrong: string[] = [];
      for (const [name, open] of SCREENS) {
        await open(page);
        await frames(page);
        for (const root of ['.content-area', '.rail', '.titlebar']) {
          wrong.push(...(await misfits(page, root)).map((what) => `${name} ${root}: ${what}`));
        }
      }
      // The form of a scheduled cleanup, from a cleanup that has not been run.
      await page.reload();
      await tour(page, 'drive');
      await tour(page, 'scan');
      await nav(page, 2);
      await tour(page, 'schedule');
      await tour(page, 'schedule-new');
      await frames(page);
      wrong.push(...(await misfits(page, '.content-area')).map((what) => `schedule: ${what}`));
      expect(wrong).toEqual([]);
    });
  }
}
