/**
 * Screen videos of workflows beside the tutorial (`EW_DOCS_VIDEO=<folder>`
 * only; the pictures of these workflows come from `screenshots.spec.ts`).
 */
import { cpSync, mkdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

import { expect, test } from '@playwright/test';

import { launchApp, queueDialogAnswer } from '../fixtures';
import { settle } from '../viewer-helpers';
import { Director, VIDEO_DIR, VIDEO_SIZE } from './director';

const PROJECTS = '/tmp/ElectronicWerk/Projects';
const BLINKY = resolve(import.meta.dirname, '../../../../crates/ew-kicad/tests/fixtures/blinky');

test('kicad import video', async () => {
  test.skip(VIDEO_DIR === '', 'videos only');
  test.setTimeout(300_000);
  rmSync(PROJECTS, { recursive: true, force: true });
  mkdirSync(PROJECTS, { recursive: true });
  // A copy next to the projects, so the dialog shows a neutral path.
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(BLINKY, kicad, { recursive: true });
  const { app, page, close } = await launchApp({
    projectsDir: PROJECTS,
    settings: { theme: 'light' },
    kicadModels: true,
    recordVideo: { dir: join(tmpdir(), 'ew-docs-video-raw'), size: VIDEO_SIZE },
  });
  await app.evaluate(({ BrowserWindow }, size) => {
    BrowserWindow.getAllWindows()[0]?.setContentSize(size.width, size.height);
  }, VIDEO_SIZE);
  await page.setViewportSize(VIDEO_SIZE);
  await expect(page.getByTestId('engine-status')).toHaveAttribute('data-state', 'ready');
  const director = new Director(page);
  await director.prepare();
  const recording = (await page.video()?.path()) ?? '';

  director.chapter('kicad');
  await director.caption(
    'Import KiCad project turns a KiCad design into an ElectronicWerk project',
  );
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await director.click(page.getByTestId('import-kicad'));
  await director.fill(page.getByTestId('kicad-import-name'), 'Blinky');
  await director.pause(800);
  await director.click(page.getByTestId('kicad-import-start'));
  const report = page.getByTestId('import-report');
  await expect(report).toBeVisible();
  await director.caption('The report lists what came over and what needs a look');
  await director.pause(1500);
  await director.click(report.getByRole('button', { name: 'Close', exact: true }).last());

  await director.caption('The schematic, ready to edit');
  const sheet = page.locator('[data-testid^="tree-doc:"]', { hasText: 'Top sheet' }).first();
  const sheetBox = await sheet.boundingBox();
  await director.glide((sheetBox?.x ?? 0) + 40, (sheetBox?.y ?? 0) + 12);
  await sheet.dblclick();
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'schematic');
  await settle(page);
  await director.pause(1500);

  await director.caption('The board, with its tracks, zones and design rules');
  const board = page.locator('[data-testid^="tree-doc:"]').filter({ hasText: /^Blinky$/u });
  const boardBox = await board.boundingBox();
  await director.glide((boardBox?.x ?? 0) + 40, (boardBox?.y ?? 0) + 12);
  await board.dblclick();
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  await settle(page);
  await director.pause(1200);
  await director.click(page.getByTestId('board-drc'));
  await expect(page.getByTestId('drc-panel')).toBeVisible();
  await director.pause(1500);

  await director.caption('And in 3D, with the models of the parts');
  await director.click(page.getByTestId('viewer-open-3d'));
  await expect(page.locator('[data-testid="view3d-canvas"][data-ready="true"]')).toBeVisible({
    timeout: 30_000,
  });
  await director.pause(3000);
  await director.caption('');
  await director.pause(600);
  await close();
  director.cut(recording, 'import');
});
