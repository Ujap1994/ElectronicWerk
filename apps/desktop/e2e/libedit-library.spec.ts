/**
 * The library editors with the base library: new items as a box around a
 * pasted pin list or copied from the base library, symbols and footprints
 * taken from the base library in the component and symbol editors, the
 * item list's context menu and keys, and pin labels in the preview.
 */
import { join } from 'node:path';

import { expect, test, type Page } from '@playwright/test';

import {
  APP_DIR,
  createProjectWithWizard,
  launchApp,
  queueDialogAnswer,
  type LaunchedApp,
} from './fixtures';

const FIXTURES = join(APP_DIR, '../../crates/ew-library/tests/fixtures/kicad');

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

/** Builds the base library from the KiCad fixture folders. */
async function installLibrary(app: LaunchedApp): Promise<void> {
  const { page } = app;
  await page.getByTestId('library').click();
  await queueDialogAnswer(app.app, FIXTURES);
  await page.getByTestId('library-local').click();
  await expect(page.getByTestId('library-manager')).toHaveAttribute('data-installed', 'true', {
    timeout: 60_000,
  });
  await page.getByTestId('library-close').click();
}

async function openLibrary(page: Page): Promise<void> {
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Library' }).first().dblclick();
  await expect(page.getByTestId('library-editor')).toBeVisible();
}

/** Picks a base library entry in the open picker. */
async function pick(page: Page, search: string, name: string, confirm = true): Promise<void> {
  const picker = page.getByTestId('library-picker');
  await expect(picker).toBeVisible();
  await picker.getByTestId('picker-search').fill(search);
  const item = picker.locator(`[data-testid^="picker-item-"][data-name="${name}"]`).first();
  await item.click();
  await expect(picker.getByTestId('picker-preview')).toBeVisible();
  if (confirm) {
    await picker.getByTestId('picker-confirm').click();
    await expect(picker).toBeHidden();
  }
}

test('starts items from pin lists and the base library', async () => {
  test.setTimeout(120_000);
  launched = await launchApp();
  const { page } = launched;
  await page.setViewportSize({ width: 1280, height: 800 });
  // The base library first (from the start screen).
  await installLibrary(launched);
  await createProjectWithWizard(page, 'Shifter Parts');
  await openLibrary(page);

  // A box symbol from a pasted pin list.
  await page.getByTestId('libedit-new').click();
  await page.getByTestId('libedit-start-box').click();
  await page.getByTestId('libedit-name-input').fill('SHIFTER');
  await page
    .getByTestId('libedit-start-pins')
    .fill('1\tVCCA\tW\n2\tA1\tI\n3\tB1\tO\n4\tGND\tW\n5\tOE\tI');
  await expect(page.getByTestId('libedit-name-dialog')).toContainText('5 pins around a box');
  await page.getByTestId('libedit-name-confirm').click();
  await expect(page.getByTestId('symbol-editor')).toBeVisible();
  await expect(page.getByTestId('item-name')).toHaveText('SHIFTER');
  await expect(page.locator('[data-testid^="pin-row-"]')).toHaveCount(5);

  // A symbol copied from the base library under its own name.
  await page.getByTestId('libedit-new').click();
  await page.getByTestId('libedit-start-library').click();
  await pick(page, 'LM', 'LM_A');
  await expect(page.getByTestId('libedit-start-chosen')).toContainText('LM_A');
  await expect(page.getByTestId('libedit-name-input')).toHaveValue('LM_A');
  await page.getByTestId('libedit-name-input').fill('OPAMP');
  await page.getByTestId('libedit-name-confirm').click();
  await expect(page.getByTestId('item-name')).toHaveText('OPAMP');
  await expect(page.getByTestId('libedit-item-OPAMP')).toBeVisible();

  // Its default footprint from the base library.
  await page.getByTestId('prop-footprint-library').click();
  await pick(page, 'SOIC', 'SOIC-8');
  await expect(page.getByTestId('prop-footprint')).toHaveValue('SOIC-8');
  await page.getByTestId('libedit-kind-footprint').click();
  await expect(page.getByTestId('libedit-item-SOIC-8')).toBeVisible();

  // A component: symbol from the project, footprint from the base library.
  await page.getByTestId('libedit-kind-component').click();
  await page.getByTestId('libedit-new').click();
  await page.getByTestId('libedit-name-input').fill('SHIFTER_0805');
  await page.getByTestId('libedit-name-confirm').click();
  await expect(page.getByTestId('component-editor')).toBeVisible();
  await page.getByTestId('component-symbol').selectOption('SHIFTER');
  await page.getByTestId('component-footprint-library').click();
  await pick(page, 'R_0805', 'R_0805');
  await expect(page.getByTestId('component-footprint')).toHaveValue('R_0805');
  // The preview names the pins.
  const preview = page.getByTestId('symbol-preview');
  await expect(preview.locator('text', { hasText: 'VCCA' })).toHaveCount(1);
  await expect(preview.locator('text', { hasText: /^5$/u })).toHaveCount(1);

  // The list: context menu and keys.
  await page.getByTestId('libedit-kind-symbol').click();
  await page.getByTestId('libedit-item-SHIFTER').click({ button: 'right' });
  await expect(page.getByTestId('libedit-item-menu')).toBeVisible();
  await page.getByTestId('libedit-item-menu-duplicate').click();
  await expect(page.getByTestId('libedit-name-input')).toHaveValue('SHIFTER_copy');
  await page.keyboard.press('Escape');
  await page.getByTestId('libedit-item-OPAMP').focus();
  await page.keyboard.press('F2');
  await expect(page.getByTestId('libedit-name-dialog')).toContainText('Rename OPAMP');
  await page.getByTestId('libedit-name-input').fill('OPAMP_1');
  await page.getByTestId('libedit-name-confirm').click();
  await expect(page.getByTestId('libedit-item-OPAMP_1')).toBeVisible();
  await page.getByTestId('libedit-item-OPAMP_1').focus();
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('libedit-delete-dialog')).toBeVisible();
  await page.getByTestId('libedit-delete-confirm').click();
  await expect(page.getByTestId('libedit-item-OPAMP_1')).toHaveCount(0);
});
