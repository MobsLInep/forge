import { defineConfig, devices } from '@playwright/test';

/**
 * E2E config. Runs the web app against the in-memory mock client
 * (`VITE_FORGE_MOCK=1`) so the flows are deterministic and need no Postgres.
 *
 * Run:  pnpm --filter @forge/web exec playwright install --with-deps
 *       pnpm --filter @forge/web test:e2e
 */
export default defineConfig({
  testDir: './e2e',
  // The real-stack multi-user spec runs against a live backend via its own
  // config (`playwright.realstack.config.ts`), not this mock dev server.
  testIgnore: /realstack\.spec\.ts/,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: {
    baseURL: 'http://localhost:5173',
    trace: 'on-first-retry',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
  webServer: {
    command: 'pnpm exec vite --port 5173 --strictPort',
    url: 'http://localhost:5173',
    reuseExistingServer: !process.env.CI,
    env: { VITE_FORGE_MOCK: '1' },
    timeout: 120_000,
  },
});
