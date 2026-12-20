import { describe, expect, it } from 'vitest';

import script from '../../../design/tour-script.md?raw';

import { chapterOfTopic, CHAPTERS } from './script';

describe('the script of the tour', () => {
  it('is the one written in design/tour-script.md, step by step', () => {
    const written = script.split(/\r?\n/).flatMap((line) => {
      const row = /^\|[^|]*\|\s*(\d)\.(\d+)\s*\|[^|]*\(`([a-z-]+)`\)\s*\|\s*(Pulsa|Mira)/.exec(
        line,
      );
      return row === null ? [] : [`${row[1]}.${row[2]} ${row[3]} ${row[4]}`];
    });
    const coded = CHAPTERS.flatMap((chapter, c) =>
      chapter.steps.map(
        (step, s) => `${c + 1}.${s + 1} ${step.anchor} ${step.act === 'press' ? 'Pulsa' : 'Mira'}`,
      ),
    );
    expect(coded).toEqual(written);
  });

  it('gives each topic its chapter', () => {
    expect(chapterOfTopic('5.2')).toBe('cleanup');
    expect(chapterOfTopic('4.1')).toBe('duplicates');
    expect(chapterOfTopic('9')).toBeNull();
  });
});
