import { defineConfig, devices } from '@playwright/test'
import { defaultDataDir } from './e2e/paths'

// Point the suite at an already-running server (e.g. the Docker container) with
// E2E_BASE_URL. Without it, Playwright starts the Rust backend and Vite itself,
// using a disposable SQLite data directory.
const externalBaseURL = process.env.E2E_BASE_URL
const baseURL = externalBaseURL ?? 'http://127.0.0.1:5173'
const dataDir = process.env.E2E_DATA_DIR ?? defaultDataDir

export default defineConfig({
  testDir: './e2e',
  timeout: 60_000,
  expect: { timeout: 10_000 },
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  globalTeardown: './e2e/global-teardown.ts',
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
  webServer: externalBaseURL
    ? undefined
    : [
        {
          command:
            'rm -rf "$EDITORS_DESK_DATA_DIR" && cargo run --manifest-path ../backend/Cargo.toml',
          url: 'http://127.0.0.1:8080/api/health',
          env: {
            EDITORS_DESK_DATA_DIR: dataDir,
            HOST: '127.0.0.1',
            PORT: '8080',
            RUST_LOG: 'info',
          },
          reuseExistingServer: !process.env.CI,
          timeout: 600_000,
          stdout: 'pipe',
          stderr: 'pipe',
        },
        {
          command: 'bun run dev --port 5173 --strictPort --host 127.0.0.1',
          url: 'http://127.0.0.1:5173',
          reuseExistingServer: !process.env.CI,
          timeout: 120_000,
          stdout: 'pipe',
          stderr: 'pipe',
        },
      ],
})
