import js from '@eslint/js';
import jsxA11y from 'eslint-plugin-jsx-a11y';
import react from 'eslint-plugin-react';
import reactHooks from 'eslint-plugin-react-hooks';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  {
    ignores: [
      'dist',
      'target',
      'src-tauri/target',
      'src-tauri/gen',
      'docs/private',
      'coverage',
      'design',
    ],
  },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  { files: ['**/*.{js,mjs}'], rules: { 'no-undef': 'off' } },
  {
    files: ['src/**/*.{ts,tsx}'],
    plugins: { react, 'react-hooks': reactHooks, 'jsx-a11y': jsxA11y },
    settings: { react: { version: '19.3' } },
    rules: {
      ...react.configs.recommended.rules,
      ...react.configs['jsx-runtime'].rules,
      ...reactHooks.configs.recommended.rules,
      ...jsxA11y.configs.recommended.rules,
      'react/no-danger': 'error',
      // Toda cadena visible sale de los catálogos i18n (REQ-037).
      'react/jsx-no-literals': ['error', { noStrings: false, allowedStrings: ['·', '/'] }],
      // Sin HTML inyectado (REQ-056) ni colores literales (T27: viven en tokens.css).
      'no-restricted-syntax': [
        'error',
        {
          selector: 'MemberExpression[property.name=/^(innerHTML|outerHTML)$/]',
          message: 'Prohibido innerHTML/outerHTML (REQ-056): pinta texto con UntrustedText.',
        },
        {
          selector: 'CallExpression[callee.property.name=/^(insertAdjacentHTML|write|writeln)$/]',
          message: 'Prohibido insertAdjacentHTML/document.write (REQ-056).',
        },
        {
          selector: 'Literal[value=/^#[0-9a-fA-F]{3,8}$/]',
          message: 'Sin colores literales: usa las variables de tokens.css.',
        },
        {
          selector: 'Literal[value=/^(rgb|rgba|hsl|hsla|oklch)[(]/]',
          message: 'Sin colores literales: usa las variables de tokens.css.',
        },
        {
          selector: 'TemplateElement[value.raw=/#[0-9a-fA-F]{6}([^0-9a-fA-F]|$)/]',
          message: 'Sin colores literales: usa las variables de tokens.css.',
        },
      ],
    },
  },
  {
    // Los tests escriben texto y colores de prueba a propósito.
    files: ['src/**/*.test.{ts,tsx}'],
    rules: { 'react/jsx-no-literals': 'off', 'no-restricted-syntax': 'off' },
  },
);
