/**
 * The 3D view in the running app: opening it from the layout editor, the
 * view controls, the selection shared with the layout editor, the 3D view
 * in its own window with live updates, STEP export and screenshots.
 */
import { existsSync, mkdtempSync, readdirSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

import { expect, test, type Page } from '@playwright/test';

import { APP_DIR, launchApp, queueDialogAnswer, type LaunchedApp } from './fixtures';
import { settle, toScreen, viewerCanvas, type Point } from './viewer-helpers';

const FIXTURE = resolve(APP_DIR, '../../crates/ew-kicad/tests/fixtures/blinky');

interface Board {
  footprints: { designator: string; at: Point; side?: string }[];
}

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

function readBoard(projectDir: string): Board {
  const dir = join(projectDir, 'pcb');
  const file = readdirSync(dir).find((name) => !name.startsWith('.'));
  return JSON.parse(readFileSync(join(dir, file ?? ''), 'utf8')) as Board;
}

async function importBlinky(app: LaunchedApp, name: string): Promise<void> {
  const { page } = app;
  await queueDialogAnswer(app.app, join(FIXTURE, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill(name);
  await page.getByTestId('kicad-import-start').click();
  const report = page.getByTestId('import-report');
  await expect(report).toBeVisible();
  await report.getByRole('button', { name: 'Close', exact: true }).last().click();
  await expect(page.getByTestId('workspace')).toBeVisible();
}

function view3d(page: Page): ReturnType<Page['locator']> {
  return page.locator('[data-testid="view3d-canvas"][data-ready="true"]');
}

/**
 * The screen position of a point on the board's top face, given as
 * fractions of its width (x) and depth (y, 0 at the front edge).
 */
async function boardPoint(page: Page, fx: number, fy: number): Promise<Point> {
  const canvas = view3d(page);
  const box = await canvas.boundingBox();
  const corners = ((await canvas.getAttribute('data-board')) ?? '')
    .split(' ')
    .map((pair) => pair.split(',').map(Number));
  const [a = [0, 0], b = [0, 0], , d = [0, 0]] = corners;
  const x = (a[0] ?? 0) + ((b[0] ?? 0) - (a[0] ?? 0)) * fx + ((d[0] ?? 0) - (a[0] ?? 0)) * fy;
  const y = (a[1] ?? 0) + ((b[1] ?? 0) - (a[1] ?? 0)) * fx + ((d[1] ?? 0) - (a[1] ?? 0)) * fy;
  return [(box?.x ?? 0) + x, (box?.y ?? 0) + y];
}

test('shows the board in 3D, live and in its own window', async () => {
  launched = await launchApp();
  const { app, page, projectsDir } = launched;
  await page.setViewportSize({ width: 1280, height: 800 });
  await importBlinky(launched, 'Board 3D');
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Board 3D' }).first().dblclick();
  await settle(page);

  // Select U1 in the layout editor.
  const board = readBoard(join(projectsDir, 'Board 3D'));
  const u1 = board.footprints.find((f) => f.designator === 'U1');
  expect(u1).toBeDefined();
  const [ux, uy] = await toScreen(viewerCanvas(page), u1?.at ?? [0, 0]);
  await page.mouse.click(ux, uy);

  // The 3D view opens in a tab next to the board and shows the selection.
  await page.getByTestId('viewer-open-3d').click();
  await expect(page.locator('[role="tab"]', { hasText: 'Board 3D (3D)' })).toBeVisible();
  await expect(view3d(page)).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('view3d-selected')).toContainText('U1');
  await expect(page.getByTestId('view3d-models')).toBeVisible();

  // Views, projection, layers and sections.
  await page.getByTestId('view3d-views').click();
  await page.getByTestId('view3d-view-top').click();
  await page.getByTestId('view3d-projection').click();
  await expect(page.getByTestId('view3d-projection')).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('view3d-show').click();
  await page.getByTestId('view3d-show-silk').uncheck();
  await page.getByTestId('view3d-show-silk').check();
  await page.getByTestId('view3d-show').click();
  await page.getByTestId('view3d-section').click();
  await page.getByTestId('view3d-section-x').check();
  await expect(page.getByTestId('view3d-section')).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('view3d-section-off').check();
  await page.getByTestId('view3d-section').click();

  // Measuring: two clicks on the board in the top view.
  await page.getByTestId('view3d-projection').click();
  await page.getByTestId('view3d-views').click();
  await page.getByTestId('view3d-view-top').click();
  await page.getByTestId('view3d-measure').click();
  await expect(page.getByTestId('view3d-measure-hint')).toBeVisible();
  // Two free spots near the board's upper corners (no parts, no holes).
  const at = await boardPoint(page, 0.1, 0.9);
  const to = await boardPoint(page, 0.9, 0.9);
  await page.mouse.click(at[0], at[1]);
  await page.mouse.click(to[0], to[1]);
  await expect(page.getByTestId('view3d-measure-label')).toContainText('Distance');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('view3d-measure-label')).toHaveCount(0);

  // Export as STEP and save a screenshot.
  const out = mkdtempSync(join(tmpdir(), 'ew-3d-'));
  const step = join(out, 'board.step');
  await queueDialogAnswer(app, step);
  await page.getByTestId('view3d-export').click();
  await page.getByTestId('view3d-export-step').click();
  await expect(page.getByTestId('view3d-message')).toContainText('Exported', { timeout: 60_000 });
  expect(readFileSync(step, 'utf8').startsWith('ISO-10303-21')).toBe(true);
  const png = join(out, 'board.png');
  await queueDialogAnswer(app, png);
  await page.getByTestId('view3d-screenshot').click();
  await expect(page.getByTestId('view3d-message')).toContainText('Saved');
  expect(existsSync(png)).toBe(true);
  expect([...readFileSync(png).subarray(1, 4)].map((c) => String.fromCharCode(c)).join('')).toBe(
    'PNG',
  );

  // A render: its own size and a transparent background.
  const render = join(out, 'render.png');
  await page.getByTestId('view3d-render').click();
  const dialog = page.getByTestId('view3d-render-dialog');
  await expect(dialog).toBeVisible();
  await page.getByTestId('view3d-render-size').selectOption('hd');
  await page.getByTestId('view3d-render-background').selectOption('transparent');
  await page.getByTestId('view3d-render-quality').selectOption('draft');
  await queueDialogAnswer(app, render);
  await page.getByTestId('view3d-render-start').click();
  await expect(dialog).toBeHidden({ timeout: 60_000 });
  await expect(page.getByTestId('view3d-message')).toContainText('Saved');
  const file = readFileSync(render);
  // IHDR: width and height, 8 bits, colour type 6 (RGBA).
  expect(file.readUInt32BE(16)).toBe(1920);
  expect(file.readUInt32BE(20)).toBe(1080);
  expect(file[25]).toBe(6);
  const corner = await page.evaluate(
    async (bytes) => {
      const bitmap = await createImageBitmap(
        new Blob([new Uint8Array(bytes)], { type: 'image/png' }),
      );
      const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
      const context = canvas.getContext('2d');
      context?.drawImage(bitmap, 0, 0);
      const at = (x: number, y: number): number[] => [
        ...(context?.getImageData(x, y, 1, 1).data ?? []),
      ];
      return { corner: at(2, 2), center: at(960, 540) };
    },
    [...file],
  );
  // The corner shows the transparent background, the middle the board.
  expect(corner.corner[3]).toBe(0);
  expect(corner.center[3]).toBe(255);

  // Its own window: it follows edits in the layout editor at once.
  const opened = app.waitForEvent('window');
  await page.getByTestId('view3d-detach').click();
  const second = await opened;
  await expect(second.getByTestId('view3d-window')).toBeVisible();
  await expect(view3d(second)).toBeVisible({ timeout: 30_000 });
  const before = Number(await view3d(second).getAttribute('data-updates'));
  await page.locator('[role="tab"]', { hasText: /^Board 3D$/u }).click();
  await settle(page);
  const [sx, sy] = await toScreen(viewerCanvas(page), u1?.at ?? [0, 0]);
  await page.mouse.click(sx, sy);
  await viewerCanvas(page).focus();
  const started = Date.now();
  await page.keyboard.press('r');
  await expect(view3d(second)).not.toHaveAttribute('data-updates', String(before));
  test.info().annotations.push({
    type: 'live update',
    description: `${String(Date.now() - started)} ms until the 3D window moved the part`,
  });
  // The selection is shared between the windows too.
  await expect(second.getByTestId('view3d-selected')).toContainText('U1');

  // Closing the project closes the 3D window.
  const closed = second.waitForEvent('close');
  await page.getByTestId('toolbar-close').click();
  await page.getByTestId('close-dont-save').click();
  await closed;
});

test('opens the 3D view from the details and the command palette', async () => {
  launched = await launchApp();
  const { page } = launched;
  await importBlinky(launched, 'Palette 3D');
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Palette 3D' }).first().click();
  await page.getByTestId('details-open-3d').click();
  await expect(view3d(page)).toBeVisible({ timeout: 30_000 });
  await page.getByTestId('tab-details').click();
  await page.keyboard.press('ControlOrMeta+Shift+P');
  await page.getByTestId('command-input').fill('3D view');
  await page.keyboard.press('Enter');
  await expect(view3d(page)).toBeVisible({ timeout: 30_000 });
});
