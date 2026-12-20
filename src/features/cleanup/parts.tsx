import { Loader } from '../../components/Loader';
import { useState } from 'react';

import { ruleText } from '../rule-texts';
import { useI18n } from '../../i18n';
import { localeOf } from '../../i18n/format';
import type { CandidateDto, IpcApi } from '../../ipc/types';
import { UntrustedText } from '../../lib/UntrustedText';
import { copyText } from './cleanup-model';

const PATHS = {
  chevron: 'M6 3.5 10.5 8 6 12.5',
  warn: 'M8 2.5 1.8 13.5h12.4zM8 6.5v3.2M8 11.6v.1',
  ok: 'M3 8.5 6.5 12 13 4.5',
} as const;

export function Icon({ name }: { name: keyof typeof PATHS }) {
  return (
    <svg className="clean-icon" data-icon={name} viewBox="0 0 16 16" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

/** Algo que tarda y no da porcentaje: qué se está haciendo y una barra que se mueve (0.4.2). */
export function Working({ text }: { text: string }) {
  return (
    <div role="status" className="working">
      <p>{text}</p>
      <Loader />
    </div>
  );
}

/**
 * Lo que la persona hace a mano (0.4.1): los pasos como texto, sin botón, y debajo el comando que
 * sí se pega tal cual en PowerShell. Nunca un botón «Copiar» sobre prosa o menús.
 */
export function ByHand({ candidate, command }: { candidate: CandidateDto; command?: string }) {
  const { lang } = useI18n();
  const steps =
    ruleText(candidate.rule_id, lang, 'steps') ??
    (lang === 'es' ? candidate.steps_es : candidate.steps_en);
  return (
    <>
      {steps !== undefined && (
        <p className="clean-steps">
          <UntrustedText value={steps} />
        </p>
      )}
      {command !== undefined && <CopyLine text={command} />}
    </>
  );
}

/** Texto que la persona copia y pega ella misma: Spacewise no lo ejecuta. */
export function CopyLine({ text }: { text: string }) {
  const { t } = useI18n();
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  return (
    <div className="clean-copy">
      <code>
        <UntrustedText value={text} />
      </code>
      <button
        type="button"
        onClick={() => void copyText(text).then((ok) => setState(ok ? 'copied' : 'failed'))}
      >
        {t('cleanup.copy')}
      </button>
      {state !== 'idle' && (
        <span role="status">{t(state === 'copied' ? 'cleanup.copied' : 'cleanup.copyFailed')}</span>
      )}
    </div>
  );
}

export function SettingsButton({ api, id }: { api: IpcApi; id: number }) {
  const { t } = useI18n();
  const [error, setError] = useState<string | null>(null);
  return (
    <div className="clean-copy">
      <button
        type="button"
        onClick={() => {
          setError(null);
          api.openSettings(id).catch((e: unknown) => {
            setError(e instanceof Error ? e.message : String(e));
          });
        }}
      >
        {t('cleanup.openSettings')}
      </button>
      {error !== null && <span role="alert">{error}</span>}
    </div>
  );
}

/** «hoy a las 15:16» o «el 12 dic 2026 a las 15:16». */
export function useWhen(): (ms: number) => string {
  const { t, lang, date } = useI18n();
  return (ms) => {
    const at = new Date(ms);
    const time = new Intl.DateTimeFormat(localeOf(lang), { timeStyle: 'short' }).format(at);
    return at.toDateString() === new Date().toDateString()
      ? t('cleanup.when.today', { time })
      : t('cleanup.when.date', { date: date(ms), time });
  };
}

/** Tamaño de una fila: con «hasta» si lo que sobra lo decide una herramienta. */
export function useAmount(): (bytes: number, upTo: boolean) => string {
  const { t, bytes } = useI18n();
  return (size, upTo) => (upTo ? t('cleanup.upTo', { size: bytes(size) }) : bytes(size));
}
