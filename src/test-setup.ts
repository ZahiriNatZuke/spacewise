import { cleanup } from '@testing-library/react';
import { afterEach } from 'vitest';

// Sin `globals`, Testing Library no limpia el DOM entre tests por su cuenta.
afterEach(() => {
  cleanup();
  // El último análisis de cada unidad se guarda en `localStorage`: cada test empieza sin ninguno.
  for (const key of Object.keys(window.localStorage)) {
    if (key.startsWith('spacewise.lastScan.')) window.localStorage.removeItem(key);
  }
});
