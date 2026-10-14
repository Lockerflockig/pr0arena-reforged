import { defineConfig, devices } from '@playwright/test'

// Ende-zu-Ende-Tests gegen den echten Stack (devapi + Backend + Frontend, siehe e2e/stack.mjs).
//   npm run test:e2e            (beim ersten Mal: npx playwright install chromium)
// Der erste Lauf baut Backend und devapi – das dauert.
//
// Nacheinander (workers: 1): Pro Account gibt es nur eine Verbindung, und alle Tests teilen sich
// denselben Stack.
export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  timeout: 90_000,
  reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: 'http://localhost:15173',
    locale: 'de-DE',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'] } },
    { name: 'handy', use: { ...devices['Pixel 7'] } },
  ],
  webServer: {
    command: 'node e2e/stack.mjs',
    url: 'http://localhost:15173',
    // erster Lauf kompiliert Backend und devapi
    timeout: 15 * 60_000,
    reuseExistingServer: !process.env.CI,
    stdout: 'pipe',
    stderr: 'pipe',
  },
})
