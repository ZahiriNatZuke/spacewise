import { useEffect, useState } from 'react';

/** Se suscribe a una media query; sin `matchMedia` (entornos viejos) devuelve `fallback`. */
export function useMediaQuery(query: string, fallback = false): boolean {
  const [matches, setMatches] = useState<boolean>(() =>
    typeof window.matchMedia === 'function' ? window.matchMedia(query).matches : fallback,
  );
  useEffect(() => {
    if (typeof window.matchMedia !== 'function') return;
    const list = window.matchMedia(query);
    const onChange = () => setMatches(list.matches);
    onChange();
    list.addEventListener('change', onChange);
    return () => list.removeEventListener('change', onChange);
  }, [query]);
  return matches;
}

export type ColorScheme = 'light' | 'dark';

/**
 * Tema efectivo (REQ-017): el de Windows, salvo que el usuario fuerce claro u oscuro en Ajustes.
 * Los colores salen de `tokens.css`: la misma media query, o `data-tema` en `<html>` si se fuerza.
 */
export function useColorScheme(choice: 'system' | 'light' | 'dark' = 'system'): ColorScheme {
  const windowsDark = useMediaQuery('(prefers-color-scheme: dark)');
  if (choice !== 'system') return choice;
  return windowsDark ? 'dark' : 'light';
}

/** «Reducir animaciones» de Windows (REQ-017). */
export function useReducedMotion(): boolean {
  return useMediaQuery('(prefers-reduced-motion: reduce)');
}
