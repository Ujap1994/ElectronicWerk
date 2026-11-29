/**
 * The version comparison: a sheet changed after its last save, compared
 * with the save and with a copy of the file, with the differences listed
 * and marked on the drawing.
 */
import { copyFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { expect, test } from '@playwright/test';

import { APP_DIR, launchApp, queueDialogAnswer, type LaunchedApp } from './fixtures';
import { commitAll } from './git-helpers';
import { openDocument } from './viewer-helpers';

const FIXTURE = resolve(APP_DIR, '../../crates/ew-kicad/tests/fixtures/blinky');

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

test('compares a sheet with its last save and with another file', async () => {
  launched = await launchApp();
  const { app, page, projectsDir } = launched;
  await queueDialogAnswer(app, join(FIXTURE, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Compare');
  await page.getByTestId('kicad-import-start').click();
  const report = page.getByTestId('import-report');
  await expect(report).toBeVisible();
  await report.getByRole('button', { name: 'Close', exact: true }).last().click();
  // A copy of the saved sheet, for a comparison of two files.
  const sheets = join(projectsDir, 'Compare', 'schematics');
  const saved = readdirSync(sheets).find((name) => name.endsWith('.ewsch')) ?? '';
  const copy = join(projectsDir, 'copy.ewsch');
  copyFileSync(join(sheets, saved), copy);

  // Everything on the sheet deleted (not saved).
  const canvas = await openDocument(page, 'Blinky');
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'schematic');
  await canvas.focus();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('dirty-indicator')).not.toHaveText('All changes saved');

  // The palette compares the open sheet with its last save.
  await page.getByTestId('open-palette').click();
  await page.getByTestId('command-input').fill('compare versions');
  await page.keyboard.press('Enter');
  const view = page.getByTestId('compare');
  await expect(view).toBeVisible();
  await expect(page.getByTestId('compare-canvas')).toHaveAttribute('data-ready', 'true');
  await expect(page.getByTestId('compare-base')).toHaveValue('saved');
  await expect(page.getByTestId('compare-target')).toHaveValue('current');
  await expect(page.getByTestId('compare-summary')).toContainText('0 added');
  await expect(page.getByTestId('compare-summary')).toContainText('removed');
  const entries = page.getByTestId('compare-entry');
  expect(await entries.count()).toBeGreaterThan(5);
  await expect(entries.first()).toHaveAttribute('data-status', 'removed');
  await expect(view.getByText('Symbol').first()).toBeVisible();
  // Removed parts are marked where they were.
  await expect(page.locator('.compare-view__mark--removed').first()).toBeAttached();
  await entries.first().click();
  await expect(entries.first()).toHaveAttribute('aria-current', 'true');
  // The project has no Git history.
  await expect(page.getByTestId('compare-no-history')).toBeVisible();
  // Removed ones hidden: nothing left in the list.
  await page.getByTestId('compare-show-removed').uncheck();
  await expect(entries).toHaveCount(0);
  await page.getByTestId('compare-show-removed').check();

  // The copy of the saved file against the last save: the same.
  await queueDialogAnswer(app, copy);
  await page.getByTestId('compare-base').selectOption('file');
  await page.getByTestId('compare-target').selectOption('saved');
  await expect(page.getByTestId('compare-summary')).toHaveText('The two versions are the same.');
  await expect(page.getByTestId('compare-base')).toHaveValue(`file:${copy}`);
});

test('compares Git revisions of a sheet', async () => {
  launched = await launchApp();
  const { app, page, projectsDir } = launched;
  await queueDialogAnswer(app, join(FIXTURE, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('History');
  await page.getByTestId('kicad-import-start').click();
  const report = page.getByTestId('import-report');
  await expect(report).toBeVisible();
  await report.getByRole('button', { name: 'Close', exact: true }).last().click();
  const dir = join(projectsDir, 'History');
  const first = await commitAll(dir, 'Imported from KiCad');

  // The sheet emptied and saved, then committed again.
  const canvas = await openDocument(page, 'Blinky');
  await canvas.focus();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('Delete');
  await page.getByTestId('toolbar-save').click();
  await expect(page.getByTestId('dirty-indicator')).toHaveText('All changes saved');
  const second = await commitAll(dir, 'Sheet cleared');

  await page.getByTestId('open-palette').click();
  await page.getByTestId('command-input').fill('compare versions');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('compare-canvas')).toHaveAttribute('data-ready', 'true');
  // Both commits are offered; the first one against the last save.
  const base = page.getByTestId('compare-base');
  await expect(base.locator(`option[value="rev:${first}"]`)).toContainText('Imported from KiCad');
  await expect(base.locator(`option[value="rev:${second}"]`)).toContainText('Sheet cleared');
  await base.selectOption(`rev:${first}`);
  await page.getByTestId('compare-target').selectOption('saved');
  await expect(page.getByTestId('compare-summary')).toContainText('removed');
  expect(await page.getByTestId('compare-entry').count()).toBeGreaterThan(5);
  // The second commit is the last save.
  await base.selectOption(`rev:${second}`);
  await expect(page.getByTestId('compare-summary')).toHaveText('The two versions are the same.');
  // The first commit as the newer version: the drawing shows its parts.
  await page.getByTestId('compare-target').selectOption(`rev:${first}`);
  await expect(page.getByTestId('compare-summary')).toContainText('0 removed');
  await expect(page.locator('.compare-view__mark--added').first()).toBeAttached();
});
