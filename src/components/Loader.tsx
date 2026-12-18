import { useEffect, useState } from 'react';

import { useReducedMotion } from '../app/media';

/** Cada cuánto salta el amarillo a otra barra (ms). */
const HOP = 900;

/** Otra de las tres barras, al azar y nunca la misma. */
export function nextBar(from: number, random: () => number = Math.random): number {
  return (from + 1 + Math.floor(random() * 2)) % 3;
}

/**
 * La marca trabajando: las tres barras del logo cambian de largo, cada una a su ritmo, y el amarillo
 * salta al azar de una a otra (0.5). Es el único cargador de la app (0.4.2). No dice nada a un lector
 * de pantalla: el texto lo pone quien lo usa.
 */
export function Loader({ size = 'sm' }: { size?: 'sm' | 'lg' }) {
  const [lit, setLit] = useState(0);
  const still = useReducedMotion();
  useEffect(() => {
    if (still) return undefined;
    const id = window.setInterval(() => setLit((at) => nextBar(at)), HOP);
    return () => window.clearInterval(id);
  }, [still]);
  return (
    <span className="loader" data-size={size} aria-hidden="true">
      {[0, 1, 2].map((at) => (
        <i key={at} data-lit={at === (still ? 0 : lit) || undefined} />
      ))}
    </span>
  );
}
