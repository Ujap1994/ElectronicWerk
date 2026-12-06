/**
 * Handling of the editors: basic parts typed in the symbol chooser, the
 * context menu of the drawing, the key overview, the guide of a first
 * board, arranging parts, the board's Tools menu and the layer panel.
 */
import { expect, test } from '@playwright/test';

import { createProjectWithWizard, launchApp, type LaunchedApp } from './fixtures';
import {
  boardTool,
  openDocument,
  settle,
  toScreen,
  viewerCanvas,
  type Point,
} from './viewer-helpers';

const MM = 1_000_000;

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

test('basic parts, the context menu, the key overview, the board guide and arranging', async () => {
  test.setTimeout(120_000);
  launched = await launchApp();
  const { page } = launched;
  await createProjectWithWizard(page, 'Handling');
  const canvas = await openDocument(page, 'Root');
  await page.getByTestId('guide-close').click();

  // A basic part from what is typed: value and package come along.
  const place = async (text: string, label: string, at: Point): Promise<void> => {
    await canvas.focus();
    await page.keyboard.press('a');
    await page.getByTestId('chooser-search').fill(text);
    await expect(page.getByTestId('chooser-quick-part')).toHaveText(label);
    await page.getByTestId('chooser-search').press('Enter');
    await expect(page.getByTestId('symbol-chooser')).toBeHidden();
    const [x, y] = await toScreen(canvas, at);
    await page.mouse.move(x, y);
    await expect(page.getByTestId('preview-symbol')).toBeVisible();
    await page.mouse.click(x, y);
    await page.keyboard.press('Escape');
  };
  const resistor: Point = [60.96 * MM, 152.4 * MM];
  const led: Point = [101.6 * MM, 152.4 * MM];
  await place('10k 0603', 'Resistor 10k · 0603', resistor);
  await expect(page.getByTestId('property-value')).toHaveValue('10k');
  await expect(page.getByTestId('property-footprint')).toHaveValue('Chip_0603_1608Metric');
  await place('LED red', 'LED red · 0805', led);
  await expect(page.getByTestId('property-value')).toHaveValue('red');

  // The parts table: every part in one row, edited together.
  await page.getByTestId('action-parts-table').click();
  const table = page.getByTestId('parts-table');
  await expect(table).toBeVisible();
  await page.getByTestId('parts-value-R1').fill('4k7');
  await page.getByTestId('parts-MPN-R1').fill('RC0603FR-074K7L');
  await page.getByTestId('parts-dnp-D1').check();
  await expect(table).toContainText('2 parts changed');
  await page.getByTestId('parts-table-apply').click();
  await expect(table).toBeHidden();
  await expect(page.getByTestId('toolbar-undo')).toHaveAttribute('title', /Edit parts/u);
  await page.getByTestId('action-parts-table').click();
  await expect(page.getByTestId('parts-value-R1')).toHaveValue('4k7');
  await expect(page.getByTestId('parts-MPN-R1')).toHaveValue('RC0603FR-074K7L');
  await expect(page.getByTestId('parts-dnp-D1')).toBeChecked();
  await page.keyboard.press('Escape');
  await expect(table).toBeHidden();

  // A right click on a part selects it and offers what can be done with it.
  const [lx, ly] = await toScreen(canvas, led);
  await page.mouse.click(lx, ly, { button: 'right' });
  const menu = page.getByTestId('canvas-menu');
  await expect(menu).toBeVisible();
  await expect(page.getByTestId('canvas-menu-delete')).toBeVisible();
  await page.getByTestId('canvas-menu-rotate').click();
  await expect(menu).toBeHidden();
  await expect(page.getByTestId('toolbar-undo')).toHaveAttribute('title', /Rotate/u);
  // On empty space: what can be added there; Escape closes the menu.
  const [ex, ey] = await toScreen(canvas, [150 * MM, 100 * MM]);
  await page.mouse.click(ex, ey, { button: 'right' });
  await expect(page.getByTestId('canvas-menu-symbol')).toBeVisible();
  await expect(page.getByTestId('canvas-menu-paste')).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  // Dragging with the right button still moves the view, without a menu.
  await page.mouse.move(ex, ey);
  await page.mouse.down({ button: 'right' });
  await page.mouse.move(ex + 60, ey + 40, { steps: 4 });
  await page.mouse.up({ button: 'right' });
  await expect(menu).toBeHidden();

  // ? lists the keys of the editor, with the keys the user set.
  await canvas.focus();
  await page.keyboard.press('?');
  const help = page.getByTestId('shortcut-help');
  await expect(help).toBeVisible();
  await expect(page.getByTestId('shortcut-help-schematic.wire')).toContainText('W');
  await page.keyboard.press('Escape');
  await expect(help).toBeHidden();

  // The board of a new project opens with its guide.
  await openDocument(page, 'Handling');
  const guide = page.getByTestId('board-guide');
  await expect(guide).toBeVisible();
  await expect(page.getByTestId('board-guide-update')).toHaveAttribute('data-done', 'false');
  await page.getByTestId('board-update').click();
  await page.getByTestId('sync-apply').click();
  await expect(page.getByTestId('board-guide-update')).toHaveAttribute('data-done', 'true');
  await expect(page.getByTestId('board-guide-place')).toHaveAttribute('data-done', 'false');

  // The Tools menu arranges the parts that wait beside the board.
  await settle(page);
  await page.keyboard.press('Escape');
  await boardTool(page, 'board-arrange-parts');
  await expect(page.getByTestId('board-guide-place')).toHaveAttribute('data-done', 'true');
  await expect(page.getByTestId('toolbar-undo')).toHaveAttribute('title', /Place/u);

  // Copy and paste on the board: the copies get the next free designators.
  await viewerCanvas(page).focus();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('ControlOrMeta+c');
  const area = await viewerCanvas(page).boundingBox();
  await page.mouse.move((area?.x ?? 0) + 200, (area?.y ?? 0) + 150);
  await page.keyboard.press('ControlOrMeta+v');
  await expect(page.getByTestId('toolbar-undo')).toHaveAttribute('title', /Paste/u);
  await page.getByTestId('toolbar-undo').click();
  await expect(page.getByTestId('toolbar-undo')).toHaveAttribute('title', /Place/u);

  // The guide hides and comes back from the Tools menu.
  await page.getByTestId('board-guide-close').click();
  await expect(guide).toBeHidden();
  await boardTool(page, 'board-guide');
  await expect(guide).toBeVisible();

  // The layer list folds away (and shows the active layer instead).
  await page.getByTestId('layers-toggle').click();
  await expect(page.getByTestId('layer-list')).toBeHidden();
  await expect(page.getByTestId('layers-toggle')).toHaveAttribute('aria-expanded', 'false');
  await page.getByTestId('layers-toggle').click();
  await expect(page.getByTestId('layer-list')).toBeVisible();

  // Split view: the top sheet beside the board.
  await page.getByTestId('split-toggle').click();
  await expect(page.getByTestId('split-view')).toBeVisible();
  await expect(page.getByTestId('viewer')).toHaveCount(2);
  await expect(page.locator('[data-testid="viewer"][data-kind="schematic"]')).toBeVisible();
  await page.getByTestId('split-toggle').click();
  await expect(page.getByTestId('viewer')).toHaveCount(1);

  // The panel beside the drawing gets wider when its edge is dragged left;
  // a double-click on the edge brings the default back.
  const side = page.locator('.viewer__side');
  const before = (await side.boundingBox())?.width ?? 0;
  const handle = page.getByTestId('side-splitter');
  const edge = await handle.boundingBox();
  const hx = (edge?.x ?? 0) + 3;
  const hy = (edge?.y ?? 0) + 200;
  await page.mouse.move(hx, hy);
  await page.mouse.down();
  await page.mouse.move(hx - 80, hy, { steps: 4 });
  await page.mouse.up();
  await expect
    .poll(async () => (await side.boundingBox())?.width ?? 0)
    .toBeGreaterThan(before + 60);
  await handle.dblclick();
  await expect.poll(async () => (await side.boundingBox())?.width ?? 0).toBeLessThan(before + 2);
});
