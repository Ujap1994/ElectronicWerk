/**
 * Plugins: installed from a folder after their permissions are shown, run
 * from the command palette in a sandbox of their own — they read and edit
 * the open project as their permissions allow, but cannot save it, reach
 * the internet or use Node.js; switched off they leave the palette.
 */
import { join, resolve } from 'node:path';

import { expect, test, type Page } from '@playwright/test';

import {
  APP_DIR,
  createProjectWithWizard,
  launchApp,
  queueDialogAnswer,
  type LaunchedApp,
} from './fixtures';
import { settle } from './viewer-helpers';

const PLUGINS = resolve(APP_DIR, 'e2e/plugins');
const EXAMPLE = resolve(APP_DIR, '../../examples/plugins/part-tools');

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

async function install(app: LaunchedApp, folder: string, permissions: RegExp): Promise<void> {
  const { page } = app;
  await page.getByTestId('open-settings').click();
  const settings = page.getByTestId('plugin-settings');
  if ((await settings.getAttribute('open')) === null) {
    await settings.locator('summary').click();
  }
  await queueDialogAnswer(app.app, folder);
  await page.getByTestId('plugin-install').click();
  await expect(page.getByTestId('plugin-offer-permissions')).toHaveText(permissions);
  await page.getByTestId('plugin-install-confirm').click();
  await expect(page.getByTestId('plugin-message')).toContainText('installed');
  await page.keyboard.press('Escape');
}

async function run(page: Page, title: string): Promise<void> {
  await page.keyboard.press('ControlOrMeta+Shift+P');
  await expect(page.getByTestId('command-palette')).toBeVisible();
  await page.getByTestId('command-input').fill(title);
  await expect(page.getByTestId('command-palette').getByRole('option')).toHaveCount(1);
  await page.keyboard.press('Enter');
}

const toast = (page: Page, text: string | RegExp) =>
  page.locator('.toast__text').filter({ hasText: text });

test('runs plugins in a sandbox with their permissions', async () => {
  test.setTimeout(180_000);
  launched = await launchApp();
  const { page } = launched;
  await page.setViewportSize({ width: 1280, height: 860 });
  await createProjectWithWizard(page, 'Plugins', 'demo');
  // The demo board carries the project's name.
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Plugins$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  await install(launched, join(PLUGINS, 'sandbox-check'), /reads and edits the project/u);
  await expect(page.getByTestId('toolbar-undo')).toBeDisabled();

  // The plugin sees the board and the engine.
  await run(page, 'Show the context');
  await expect(toast(page, /Sandbox check: kind=pcb selected=0 engine=\d/u)).toBeVisible();

  // An edit, one step to undo.
  await run(page, 'Change the value of the first part');
  await expect(toast(page, /Sandbox check: changed /u)).toBeVisible();
  await expect(page.getByTestId('toolbar-undo')).toBeEnabled();

  // What a plugin must not do.
  await run(page, 'Try to save the project');
  await expect(toast(page, /project\.save is not allowed for this plugin/u)).toBeVisible();
  await run(page, 'Try to reach the internet');
  await expect(toast(page, 'network: blocked')).toBeVisible();
  await run(page, 'Try to use Node.js');
  await expect(toast(page, 'node: undefined/undefined')).toBeVisible();
  await run(page, 'Fail on purpose');
  await expect(toast(page, /Sandbox check failed: on purpose/u)).toBeVisible();

  // Read only: no edits.
  await install(launched, join(PLUGINS, 'read-only'), /^reads the project/u);
  await run(page, 'Try to edit');
  await expect(toast(page, /design\.set is not allowed for this plugin/u)).toBeVisible();

  // The example plugin of the documentation.
  await install(launched, EXAMPLE, /reads and edits the project/u);
  await run(page, 'Summary of the parts');
  await expect(toast(page, /Part tools: \d+ parts, \d+ values/u)).toBeVisible();

  // Switched off, its commands leave the palette; removed, it is gone.
  await page.getByTestId('open-settings').click();
  await page.getByTestId('plugin-settings').locator('summary').click();
  await page.getByTestId('plugin-enabled-sandbox-check').uncheck();
  await page.getByTestId('plugin-remove-read-only').click();
  await expect(page.getByTestId('plugin-read-only')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+Shift+P');
  await page.getByTestId('command-input').fill('Sandbox check');
  await expect(page.getByTestId('command-palette').getByRole('option')).toHaveCount(0);
  await page.keyboard.press('Escape');
});
