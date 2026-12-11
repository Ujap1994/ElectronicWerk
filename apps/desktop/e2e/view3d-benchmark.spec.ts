/**
 * 3D view benchmark: opens the 3D view of a large board, turns it and
 * measures the frame rate, then edits the board in the layout editor and
 * measures how long the 3D window takes to follow (the parts and the
 * board layers).
 *
 * Runs only when EW_PERF_PROJECT points to a project (for example one made
 * with `ewerk synth L <dir>`); EW_PERF_BOARD names its board in the project
 * tree or its document id (default "Board"). Writes test-results/view3d-benchmark.json and,
 * with EW_PERF_SHOTS=1, screenshots of the turning board next to it.
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { expect, test, type Locator, type Page } from '@playwright/test';

import { APP_DIR, launchApp, queueDialogAnswer, type LaunchedApp } from './fixtures';
import { settle, toScreen, viewerCanvas, type Point } from './viewer-helpers';

const PROJECT = process.env['EW_PERF_PROJECT'] ?? '';
/** The board's name in the project tree, or its document id. */
const BOARD = process.env['EW_PERF_BOARD'] ?? 'Board';
const BOARD_ID = /^[0-9a-f-]{36}$/u.test(BOARD);
const SHOTS = process.env['EW_PERF_SHOTS'] === '1';
const OUT = join(APP_DIR, 'test-results', 'view3d-benchmark');

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

function view3d(page: Page): Locator {
  return page.locator('[data-testid="view3d-canvas"][data-ready="true"]');
}

/** A footprint near the middle of the board (board coordinates, nm). */
function middlePart(project: string): Point {
  const dir = join(project, 'pcb');
  const file = readdirSync(dir).find((name) => name.endsWith('.ewpcb')) ?? '';
  const board = JSON.parse(readFileSync(join(dir, file), 'utf8')) as {
    footprints: { at: Point; side?: string }[];
  };
  const top = board.footprints.filter((f) => f.side !== 'bottom');
  const xs = top.map((f) => f.at[0]).sort((a, b) => a - b);
  const ys = top.map((f) => f.at[1]).sort((a, b) => a - b);
  const mid: Point = [xs[xs.length >> 1] ?? 0, ys[ys.length >> 1] ?? 0];
  const distance = (p: Point): number => Math.hypot(p[0] - mid[0], p[1] - mid[1]);
  return [...top].sort((a, b) => distance(a.at) - distance(b.at))[0]?.at ?? mid;
}

/** Waits until a numeric attribute differs from `before`; returns the time. */
async function until(locator: Locator, name: string, before: string): Promise<number> {
  const started = Date.now();
  await expect(locator).not.toHaveAttribute(name, before, { timeout: 120_000 });
  return Date.now() - started;
}

test('the 3D view of a large board turns smoothly and follows edits', async () => {
  test.skip(PROJECT === '', 'set EW_PERF_PROJECT to a large project');
  test.setTimeout(600_000);
  mkdirSync(OUT, { recursive: true });
  launched = await launchApp();
  const { app, page } = launched;
  await page.setViewportSize({ width: 1400, height: 900 });
  await queueDialogAnswer(app, PROJECT);
  await page.getByTestId('open-project').click();
  await page.getByTestId('workspace').waitFor({ timeout: 120_000 });
  // Edits of an earlier run are not saved: leave them.
  const discard = page.getByTestId('recovery-discard');
  const recovered = await discard.waitFor({ state: 'visible', timeout: 2_000 }).then(
    () => true,
    () => false,
  );
  if (recovered) {
    await discard.click();
  }
  const treeItem = BOARD_ID
    ? page.getByTestId(`tree-doc:${BOARD}`)
    : page.locator('[data-testid^="tree-doc:"]', { hasText: BOARD }).first();
  await treeItem.dblclick();
  await viewerCanvas(page).waitFor({ timeout: 120_000 });
  await settle(page);

  // The 3D view in its own window, next to the layout editor.
  let started = Date.now();
  await page.getByTestId('viewer-open-3d').click();
  await expect(view3d(page)).toBeVisible({ timeout: 300_000 });
  const openMs = Date.now() - started;
  const opened = app.waitForEvent('window');
  await page.getByTestId('view3d-detach').click();
  const second = await opened;
  await second.setViewportSize({ width: 1200, height: 800 });
  const canvas = view3d(second);
  await expect(canvas).toBeVisible({ timeout: 300_000 });
  await expect(canvas).toHaveAttribute('data-scenes', /^[1-9]/u, { timeout: 300_000 });

  // Turning: drag across the canvas in small steps.
  const box = await canvas.boundingBox();
  const cx = (box?.x ?? 0) + (box?.width ?? 0) / 2;
  const cy = (box?.y ?? 0) + (box?.height ?? 0) / 2;
  await second.mouse.move(cx, cy);
  await second.mouse.down();
  // Frame times while turning (recorded in the window until stopped).
  await second.evaluate(() => {
    const record = window as unknown as { frames: number[]; recording: boolean };
    record.frames = [];
    record.recording = true;
    const step = (time: number): void => {
      record.frames.push(time);
      if (record.recording) {
        requestAnimationFrame(step);
      }
    };
    requestAnimationFrame(step);
  });
  for (let i = 1; i <= 12; i += 1) {
    await second.mouse.move(cx + i * 22, cy - i * 9, { steps: 4 });
    if (SHOTS && i % 3 === 0) {
      await second.screenshot({ path: join(OUT, `turn-${String(i)}.png`) });
    }
  }
  await second.mouse.up();
  const frameTimes = await second.evaluate(() => {
    const record = window as unknown as { frames: number[]; recording: boolean };
    record.recording = false;
    return record.frames;
  });
  if (SHOTS) {
    // Far away and flat: where depth precision runs out first.
    for (const [name, delta] of [
      ['far', 1200],
      ['near', -2400],
    ] as const) {
      await second.mouse.move(cx, cy);
      for (let i = 0; i < 6; i += 1) {
        await second.mouse.wheel(0, delta / 6);
      }
      await second.waitForTimeout(300);
      await second.screenshot({ path: join(OUT, `zoom-${name}.png`) });
    }
  }
  const frames = frameTimes.slice(1).map((t, i) => t - (frameTimes[i] ?? t));

  // Edits in the layout editor: turn a part near the middle.
  await treeItem.dblclick();
  await viewerCanvas(page).waitFor();
  await settle(page);
  const part = middlePart(PROJECT);
  const edits: { parts: number; board: number }[] = [];
  for (let i = 0; i < 3; i += 1) {
    const [sx, sy] = await toScreen(viewerCanvas(page), part);
    await page.mouse.click(sx, sy);
    await viewerCanvas(page).focus();
    const parts = (await canvas.getAttribute('data-updates')) ?? '';
    const scenes = (await canvas.getAttribute('data-scenes')) ?? '';
    started = Date.now();
    await page.keyboard.press('r');
    const partsMs = await until(canvas, 'data-updates', parts);
    await expect(canvas).not.toHaveAttribute('data-scenes', scenes, { timeout: 120_000 });
    edits.push({ parts: partsMs, board: Date.now() - started });
    await second.waitForTimeout(500);
  }

  const result = {
    openMs,
    frameMs: frames.reduce((a, b) => a + b, 0) / Math.max(1, frames.length),
    edits,
  };
  writeFileSync(join(APP_DIR, 'test-results', 'view3d-benchmark.json'), JSON.stringify(result));
  test.info().annotations.push({ type: '3d', description: JSON.stringify(result) });
});
