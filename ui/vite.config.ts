import { defineConfig } from 'vite';

// The page. Served by the application itself: see src/main/files.ts.
export default defineConfig({
  root: 'src/renderer',
  base: './',
  build: {
    outDir: '../../dist/page',
    emptyOutDir: true,
    // The version of Chromium is known: nothing to translate for older ones.
    target: 'esnext',
    modulePreload: { polyfill: false },
    assetsInlineLimit: 0,
  },
});
