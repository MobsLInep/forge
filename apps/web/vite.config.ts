import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  // Tauri expects a fixed port and serves the same dev server in the desktop shell.
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['./src/test/setup.ts'],
    css: true,
    // Unit/component tests live in src. Playwright e2e specs (e2e/) are run
    // separately via `test:e2e`, not Vitest.
    include: ['src/**/*.{test,spec}.{ts,tsx}'],
  },
});
