import { defineConfig, devices } from '@playwright/test';

/**
 * Real-stack E2E config — drives the app against a *running* forge stack
 * (api + sync + Postgres + Redis), not the in-memory mock. Used for the
 * multi-user realtime happy path, which needs a real sync server.
 *
 * Unlike `playwright.config.ts`, this does NOT start a dev server: bring the
 * stack up first (e.g. `docker compose -f docker-compose.prod.yml up`, single
 * origin at :8088) and point the config at it:
 *
 *   E2E_BASE_URL=http://localhost:8088 \
 *   E2E_API_URL=http://localhost:8088/api \
 *     pnpm exec playwright test -c playwright.realstack.config.ts
 *
 * The CI `e2e` workflow wires this up automatically.
 */
const baseURL = process.env.E2E_BASE_URL ?? 'http://localhost:8088';

export default defineConfig({
  testDir: './e2e',
  testMatch: /.*realstack\.spec\.ts/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: {
    baseURL,
    trace: 'on-first-retry',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
});
