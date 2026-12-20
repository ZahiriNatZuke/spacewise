import { useEffect, useState } from 'react';

import type { AppearanceDto, IpcApi } from '../ipc/types';
import { readableAccent, tintedPalette } from '../lib/accent';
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
  /** Only the real app dresses `<html>`; the example of the tour takes it as it is. */
  on = true,
) {
  const color = on && accent === 'windows' ? (appearance?.accent ?? null) : null;
  useEffect(() => {
    const colors = color === null ? null : readableAccent(color, scheme);
    if (colors === null) return;
    const { style } = document.documentElement;
    const applied = {
      '--color-accent': colors.accent,
      '--color-accent-ink': colors.ink,
      ...tintedPalette(color!, scheme),
    };
    for (const [name, value] of Object.entries(applied)) style.setProperty(name, value);
    return () => {
      for (const name of Object.keys(applied)) style.removeProperty(name);
    };
  }, [color, scheme]);

  const material = (on ? appearance?.material : undefined) ?? 'solid';
  useEffect(() => {
    const root = document.documentElement;
    if (material === 'solid') return;
    root.setAttribute('data-material', material);
    return () => root.removeAttribute('data-material');
  }, [material]);
}
