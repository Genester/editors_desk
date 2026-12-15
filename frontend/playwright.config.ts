import { defineConfig, devices } from '@playwright/test'

// Point the suite at an already-running server (e.g. the Docker container) with
// E2E_BASE_URL. Without it, Playwright starts the backend itself via `make`.
const baseURL = process.env.E2E_BASE_URL ?? 'http://127.0.0.1:8080'
const externalServer = Boolean(process.env.E2E_BASE_URL)

export default defineConfig({
  testDir: './e2e',
  timeout: 60_000,
  expect: { timeout: 10_000 },
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI
    ? [['github'], ['html', { open: 'never' }]]
    : [['list'], ['html', { open: 'never' }]],
  use: {
    baseURL,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    video: 'retain-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
  webServer: externalServer
    ? undefined
    : {
        command: 'make -C .. dev-backend',
        url: `${baseURL}/api/health`,
        reuseExistingServer: !process.env.CI,
        timeout: 300_000,
        stdout: 'pipe',
        stderr: 'pipe',
      },
})
