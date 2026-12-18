import { useEffect, useState } from 'react';

import type { AppearanceDto, IpcApi } from '../ipc/types';
import { readableAccent } from '../lib/accent';
import type { AccentChoice } from './state';

/** Lo que Windows deja poner ahora: su color, el material de la ventana y por qué no otro. */
export function useAppearance(api: IpcApi): AppearanceDto | null {
  const [appearance, setAppearance] = useState<AppearanceDto | null>(null);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | null = null;
    const adopt = (dto: AppearanceDto) => {
      if (alive) setAppearance(dto);
    };
    api.onAppearanceChanged(adopt).then(
      (fn) => {
        if (alive) stop = fn;
        else fn();
      },
      () => undefined,
    );
    // Sin respuesta quedan los colores propios y el fondo sólido.
    api.getAppearance().then(adopt, () => undefined);
    return () => {
      alive = false;
      stop?.();
    };
  }, [api]);
  return appearance;
}

/** Lleva el acento y el material a `<html>`, de donde los toma el CSS. */
export function useApplyAppearance(
  appearance: AppearanceDto | null,
  accent: AccentChoice,
  scheme: 'light' | 'dark',
) {
  const color = accent === 'windows' ? (appearance?.accent ?? null) : null;
  useEffect(() => {
    const colors = color === null ? null : readableAccent(color, scheme);
    if (colors === null) return;
    const { style } = document.documentElement;
    style.setProperty('--color-accent', colors.accent);
    style.setProperty('--color-accent-ink', colors.ink);
    return () => {
      style.removeProperty('--color-accent');
      style.removeProperty('--color-accent-ink');
    };
  }, [color, scheme]);

  const material = appearance?.material ?? 'solid';
  useEffect(() => {
    const root = document.documentElement;
    if (material === 'solid') return;
    root.setAttribute('data-material', material);
    return () => root.removeAttribute('data-material');
  }, [material]);
}
