import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
    passWithNoTests: true,
    // Sin esto Vitest entrega vacío cualquier CSS, también el pedido con `?raw`, y la prueba que
    // busca literales pasa sin mirar nada.
    css: { include: [/\?raw/] },
    setupFiles: ['src/test-setup.ts'],
  },
});
