import { useEffect, useId, useRef, useState } from 'react';

import { useI18n } from '../i18n';
import { readTime } from '../lib/time';
import './time-field.css';

const DAY = 24 * 60;
const STEP = 5;
const HOURS = Array.from({ length: 24 }, (_, i) => i);
const MINUTES = Array.from({ length: 60 / STEP }, (_, i) => i * STEP);
const pad = (n: number) => String(n).padStart(2, '0');
const show = (total: number) => `${pad(Math.floor(total / 60))}:${pad(total % 60)}`;

function Numbers({
  name,
  values,
  now,
  onPick,
}: {
  name: string;
  values: readonly number[];
  now: number | null;
  onPick: (value: number) => void;
}) {
  return (
    <div role="group" aria-label={name}>
      <p aria-hidden="true">{name}</p>
      <div className="time-grid">
        {values.map((n) => (
          <button key={n} type="button" aria-pressed={n === now} onClick={() => onPick(n)}>
            {pad(n)}
          </button>
        ))}
      </div>
    </div>
  );
}

/**
 * Hora del día en 24 horas: se escribe, se mueve con las flechas o se elige en un panel con las horas
 * y los minutos. El valor es siempre el texto del campo; al salir de él se deja como `HH:MM`.
 */
export function TimeField({
  label,
  value,
  invalid = false,
  onChange,
}: {
  label: string;
  value: string;
  invalid?: boolean;
  onChange: (value: string) => void;
}) {
  const { t } = useI18n();
  const id = useId();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const total = readTime(value);
  const hour = total === null ? null : Math.floor(total / 60);
  const minute = total === null ? null : total % 60;

  useEffect(() => {
    if (!open) return undefined;
    const el = panel.current;
    el?.scrollIntoView?.({ block: 'nearest' });
    (
      el?.querySelector<HTMLElement>('[aria-pressed="true"]') ??
      el?.querySelector<HTMLElement>('button')
    )?.focus();
    const away = (event: Event) => {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      setOpen(false);
      toggle.current?.focus();
    };
    document.addEventListener('pointerdown', away);
    document.addEventListener('focusin', away);
    document.addEventListener('keydown', escape);
    return () => {
      document.removeEventListener('pointerdown', away);
      document.removeEventListener('focusin', away);
      document.removeEventListener('keydown', escape);
    };
  }, [open]);

  return (
    <div className="time-field" ref={box}>
      <label htmlFor={id}>{label}</label>
      <div className="time-box">
        <input
          id={id}
          type="text"
          inputMode="numeric"
          autoComplete="off"
          maxLength={5}
          value={value}
          aria-invalid={invalid || undefined}
          onChange={(event) => onChange(event.target.value)}
          onBlur={() => {
            if (total !== null) onChange(show(total));
          }}
          onKeyDown={(event) => {
            const by = event.key === 'ArrowUp' ? STEP : event.key === 'ArrowDown' ? -STEP : 0;
            if (by === 0 || total === null) return;
            event.preventDefault();
            onChange(show((total + by + DAY) % DAY));
          }}
        />
        <button
          ref={toggle}
          type="button"
          aria-expanded={open}
          aria-controls={`${id}-panel`}
          aria-label={t('schedule.timePick')}
          onClick={() => setOpen(!open)}
        >
          <svg className="btn-icon" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="5.5" />
            <path d="M8 4.8V8l2.2 1.4" />
          </svg>
        </button>
        {open && (
          <div className="time-panel" id={`${id}-panel`} ref={panel}>
            <Numbers
              name={t('schedule.hours')}
              values={HOURS}
              now={hour}
              onPick={(n) => onChange(show(n * 60 + (minute ?? 0)))}
            />
            <Numbers
              name={t('schedule.minutes')}
              values={MINUTES}
              now={minute}
              onPick={(n) => {
                onChange(show((hour ?? 0) * 60 + n));
                setOpen(false);
                toggle.current?.focus();
              }}
            />
          </div>
        )}
      </div>
    </div>
  );
}
