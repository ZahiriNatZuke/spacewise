import { useLayoutEffect, useRef } from 'react';

import { useI18n } from '../../i18n';
import type { CleanupOutputEvent } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';
import { useElapsed } from './RunFeed';

export interface TerminalEntry extends CleanupOutputEvent {
  tool: string;
  command: string;
}

/** A esta distancia del final (px) se sigue lo nuevo; más arriba, la persona está leyendo. */
const FOLLOW = 24;

/**
 * Vista de terminal (0.4.2): el comando de cada herramienta y lo que responde, mientras corre. Si no
 * escribe nada se dice que sigue trabajando, cuánto lleva y cuánto va liberando.
 */
export function RunTerminal({
  entries,
  running,
  stepSince,
}: {
  entries: readonly TerminalEntry[];
  /** Id del paso en marcha, si lo ejecuta una herramienta. */
  running: number | null;
  stepSince: number | null;
}) {
  const { t, bytes, number } = useI18n();
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const now = entries.find((e) => e.id === running);
  const elapsed = useElapsed(now === undefined ? null : stepSince) ?? 0;
  useLayoutEffect(() => {
    const el = box.current;
    if (el !== null && follow.current) el.scrollTop = el.scrollHeight;
  }, [entries]);
  if (entries.length === 0) return null;
  return (
    <section className="run-term" aria-label={t('cleanup.terminal.title')}>
      <div
        ref={box}
        className="run-term-text"
        role="group"
        aria-label={t('cleanup.terminal.output')}
        // Con el teclado también se puede subir a leer.
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        onScroll={(event) => {
          const el = event.currentTarget;
          follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < FOLLOW;
        }}
      >
        {entries.map((entry) => (
          <div key={entry.id} className="run-term-entry">
            <p className="run-term-command">
              <span aria-hidden="true">{'> '}</span>
              <UntrustedText value={entry.command} />
            </p>
            {entry.lines.map((line, at) => (
              <p key={at}>
                <UntrustedText value={line} />
              </p>
            ))}
            {entry.lines.length === 0 && (
              <p className="run-term-quiet">
                {t(entry.id === running ? 'cleanup.terminal.quiet' : 'cleanup.terminal.nothing', {
                  tool: untrustedLabel(entry.tool),
                })}
              </p>
            )}
          </div>
        ))}
      </div>
      {now !== undefined && (
        <p className="run-term-state">
          <i className="live" aria-hidden="true" />
          {t('cleanup.terminal.working', { tool: untrustedLabel(now.tool) })}{' '}
          <span className="num">
            {elapsed < 60
              ? t('cleanup.feed.elapsedSeconds', { s: number(elapsed) })
              : t('cleanup.feed.elapsedMinutes', {
                  m: number(Math.floor(elapsed / 60)),
                  s: number(elapsed % 60),
                })}
            {now.freed !== undefined &&
              now.freed > 0 &&
              ` · ${t('cleanup.terminal.freed', { size: bytes(now.freed) })}`}
          </span>
        </p>
      )}
    </section>
  );
}
