import js from '@eslint/js';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
export default [
  js.configs.recommended,
  ...svelte.configs['flat/recommended'],
  { ignores: ['src/pkg/**', 'dist/**'] },
  { languageOptions: { globals: { ...globals.browser, ...globals.node } }, files: ['**/*.svelte', '**/*.js'], rules: { 'svelte/no-dom-manipulating': 'warn', 'svelte/require-each-key': 'warn', 'svelte/no-at-html-tags': 'warn', 'no-unused-vars': 'warn', 'svelte/valid-compile': 'warn' } }
];