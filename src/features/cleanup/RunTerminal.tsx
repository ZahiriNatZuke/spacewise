import { useLayoutEffect, useRef } from 'react';

import { useI18n } from '../../i18n';
import type { CleanupOutputEvent } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { untrustedLabel } from '../../lib/untrusted-text';

export interface TerminalEntry extends CleanupOutputEvent {
  tool: string;
  command: string;
}

/** A esta distancia del final (px) se sigue lo nuevo; más arriba, la persona está leyendo. */
const FOLLOW = 24;

/**
 * Vista de terminal (0.4.2): el comando de la herramienta del paso en marcha y lo que responde. Lo del
 * paso anterior no se queda, para que no parezca de este (0.5). Si no escribe nada se dice que sigue
 * trabajando y cuánto va liberando.
 */
export function RunTerminal({ entry }: { entry: TerminalEntry }) {
  const { t, bytes } = useI18n();
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  useLayoutEffect(() => {
    const el = box.current;
    if (el !== null && follow.current) el.scrollTop = el.scrollHeight;
  }, [entry]);
  const tool = untrustedLabel(entry.tool);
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
        <p className="run-term-command">
          <span aria-hidden="true">{'> '}</span>
          <UntrustedText value={entry.command} selectable />
        </p>
        {entry.lines.map((line, at) => (
          <p key={at}>
            <UntrustedText value={line} selectable />
          </p>
        ))}
        {entry.lines.length === 0 && (
          <p className="run-term-quiet">{t('cleanup.terminal.quiet', { tool })}</p>
        )}
      </div>
      <p className="run-term-state">
        <i className="live" aria-hidden="true" />
        {t('cleanup.terminal.working', { tool })}
        {entry.freed !== undefined && entry.freed > 0 && (
          <span className="num">{t('cleanup.terminal.freed', { size: bytes(entry.freed) })}</span>
        )}
      </p>
    </section>
  );
}
