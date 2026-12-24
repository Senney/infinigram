import { defineConfig } from 'vite';
import { viewer } from './build/viewer.ts';
// Relative paths, so the built page also works from a file (the desktop app) or any folder on a web server.
export default defineConfig({
  base: './',
  plugins: [viewer()],
  build: { target: 'es2023', chunkSizeWarningLimit: 1200 },
});
