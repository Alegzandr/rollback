import { builtinModules } from 'node:module';
import { defineConfig } from 'vite';

// The main process and the preload script, each in a single file.
export default defineConfig({
  build: {
    outDir: 'dist',
    emptyOutDir: false,
    target: 'esnext',
    minify: false,
    lib: { entry: { main: 'src/main/main.ts', preload: 'src/main/preload.ts' }, formats: ['cjs'] },
    rollupOptions: {
      external: ['electron', ...builtinModules, ...builtinModules.map((name) => `node:${name}`)],
      output: { entryFileNames: '[name].cjs' },
    },
  },
});
