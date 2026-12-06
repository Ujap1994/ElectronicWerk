import { resolve } from 'node:path';

import { defineConfig } from '@playwright/test';

// The workers inherit the folder for the videos (see e2e/docs/director.ts).
process.env['EW_DOCS_VIDEO'] ??= resolve(import.meta.dirname, '../../docs/public/videos');

/** Screen videos for the documentation (not part of the test suite). */
export default defineConfig({
  testDir: './e2e/docs',
  testMatch: ['tutorial.spec.ts', 'walkthroughs.spec.ts'],
  outputDir: './test-results/videos',
  timeout: 900_000,
  expect: { timeout: 15_000 },
  workers: 1,
  reporter: 'list',
});
