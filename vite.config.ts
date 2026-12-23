import { defineConfig } from 'vite';
// Relative paths, so the built page also works from a file (the desktop app) or any folder on a web server.
export default defineConfig({ base: './', build: { target: 'es2023', chunkSizeWarningLimit: 1200 } });
