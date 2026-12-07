/**
 * Prices and stock: the user's keys go into the settings, the parts table
 * asks Mouser and DigiKey (a local stand-in for both APIs) and shows the
 * best offer, the stock and the totals for the number of boards.
 */
import { expect, test } from '@playwright/test';

import { createProjectWithWizard, launchApp, type LaunchedApp } from './fixtures';
import { startSupplierServer, type SupplierServer } from './supplier-server';
import { openDocument, toScreen } from './viewer-helpers';

const MM = 1_000_000;

let launched: LaunchedApp | undefined;
let server: SupplierServer | undefined;

test.beforeAll(async () => {
  server = await startSupplierServer();
});

test.afterAll(async () => {
  await server?.close();
});

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

test('the parts table shows prices and stock with the user’s keys', async () => {
  test.setTimeout(120_000);
  launched = await launchApp({ env: { EW_SUPPLIER_BASE: server?.url ?? '' } });
  const { page } = launched;
  await createProjectWithWizard(page, 'Prices');
  const canvas = await openDocument(page, 'Root');
  await page.getByTestId('guide-close').click();

  // Two 10 kΩ resistors with a part number.
  for (const x of [60.96, 76.2]) {
    await canvas.focus();
    await page.keyboard.press('a');
    await page.getByTestId('chooser-search').fill('10k 0603');
    await page.getByTestId('chooser-search').press('Enter');
    await expect(page.getByTestId('symbol-chooser')).toBeHidden();
    const [sx, sy] = await toScreen(canvas, [x * MM, 152.4 * MM]);
    await page.mouse.move(sx, sy);
    // The part follows the pointer before the click places it.
    await expect(page.getByTestId('preview-symbol')).toBeVisible();
    await page.mouse.click(sx, sy);
    await expect(page.getByTestId('preview-symbol')).toHaveCount(1);
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('preview-symbol')).toHaveCount(0);
  }
  await page.getByTestId('action-parts-table').click();
  // Both resistors are placed (one line for equal parts).
  await expect(page.getByRole('cell', { name: 'R1, R2', exact: true })).toBeVisible();
  await page.getByTestId('parts-MPN-R1').fill('RC0603FR-0710KL');
  await page.getByTestId('parts-table-apply').click();

  // Without keys the table says where to set them up.
  await page.getByTestId('action-parts-table').click();
  await page.getByTestId('parts-table-prices').click();
  await expect(page.getByTestId('parts-table-error')).toContainText('settings');
  await page.keyboard.press('Escape');

  // The keys, kept by the main process: the fields only say "set".
  await page.getByTestId('open-settings').click();
  await page.getByTestId('supplier-settings').locator('summary').click();
  await page.getByTestId('supplier-mouser-key').fill('mouser-key');
  await page.getByTestId('supplier-digikey-id').fill('client-id');
  await page.getByTestId('supplier-digikey-secret').fill('client-secret');
  await page.getByTestId('supplier-save').click();
  await expect(page.getByTestId('supplier-settings')).toContainText('Mouser Search API key · set');
  await expect(page.getByTestId('supplier-mouser-key')).toHaveValue('');
  await page.keyboard.press('Escape');

  // 2 parts × 10 boards = 20: DigiKey has only 4, so Mouser's 0.02 € wins.
  await page.getByTestId('action-parts-table').click();
  await page.getByTestId('parts-table-boards').fill('10');
  await page.getByTestId('parts-table-prices').click();
  const offer = page.getByTestId('parts-offer-603-RC0603FR-0710KL');
  await expect(offer).toBeVisible();
  await expect(page.getByTestId('parts-table-status')).toContainText('Parts for 10 boards');
  await expect(page.getByTestId('parts-table-status')).toContainText('0.40');
  // With one board the cheaper DigiKey offer has enough stock.
  await page.getByTestId('parts-table-boards').fill('1');
  await expect(page.getByTestId('parts-offer-311-10.0KHRCT-ND')).toBeVisible();
  const asked = server?.asked ?? [];
  expect(asked.filter((line) => line.startsWith('POST /api/v1/search/keyword'))).toHaveLength(1);
  expect(asked).toContain('POST /v1/oauth2/token');
});
