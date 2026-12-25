import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests',
  testMatch: '**/*.spec.ts',
  workers: 1,
  use: { browserName: 'chromium', channel: process.env.LUCIVEHO_CHROME ? 'chrome' : undefined, baseURL: 'http://127.0.0.1:1420' },
  webServer: { command: 'npm run dev', url: 'http://127.0.0.1:1420', reuseExistingServer: true },
});
