/**
 * Stability: opening and closing documents again and again must not let
 * the memory of the user interface grow.
 */
import { expect, test } from '@playwright/test';

import { createProjectWithWizard, launchApp } from './fixtures';

test('opening and closing documents does not leak memory', async () => {
  test.setTimeout(600_000);
  const launched = await launchApp();
  const { page } = launched;
  await page.setViewportSize({ width: 1280, height: 800 });
  await createProjectWithWizard(page, 'Leak Demo', 'demo');
  const cdp = await page.context().newCDPSession(page);
  const heap = async (): Promise<number> => {
    await cdp.send('HeapProfiler.collectGarbage');
    await page.waitForTimeout(200);
    await cdp.send('HeapProfiler.collectGarbage');
    const usage = (await cdp.send('Runtime.getHeapUsage')) as { usedSize: number };
    return usage.usedSize / 1e6;
  };
  const board = page.locator('[data-testid^="tree-doc:"]', { hasText: 'Leak Demo' }).first();
  const sheet = page.locator('[data-testid^="tree-doc:"]', { hasText: 'Root' }).first();
  const samples: number[] = [];
  for (let round = 0; round < 30; round += 1) {
    for (const doc of [board, sheet]) {
      await doc.dblclick();
      await expect(page.locator('[data-testid="viewer-canvas"]').first()).toBeVisible();
      await page.waitForTimeout(150);
    }
    // Close every tab but the details.
    for (let i = 0; i < 5; i += 1) {
      const close = page.locator('[data-testid^="tab-close"]').first();
      if ((await close.count()) === 0) break;
      await close.click();
    }
    if (round % 5 === 4) {
      samples.push(await heap());
    }
  }
  await launched.close();
  // A few hundred kilobytes of caches are fine; a leak grows with every round.
  const first = samples[0] ?? 0;
  const last = samples.at(-1) ?? 0;
  expect(last - first, `heap ${samples.map((s) => s.toFixed(1)).join(' → ')} MB`).toBeLessThan(3);
});

test('views, panels and dialogs do not leak memory, in the window or the engine', async () => {
  test.setTimeout(900_000);
  const launched = await launchApp();
  const { app, page } = launched;
  await page.setViewportSize({ width: 1280, height: 800 });
  await createProjectWithWizard(page, 'Leak Views', 'demo');
  const cdp = await page.context().newCDPSession(page);
  const heap = async (): Promise<number> => {
    await cdp.send('HeapProfiler.collectGarbage');
    await page.waitForTimeout(200);
    await cdp.send('HeapProfiler.collectGarbage');
    const usage = (await cdp.send('Runtime.getHeapUsage')) as { usedSize: number };
    return usage.usedSize / 1e6;
  };
  // The working set of the engine (the utility process), in MB.
  const engine = async (): Promise<number> => {
    const metrics = await app.evaluate(({ app: electron }) =>
      electron
        .getAppMetrics()
        .filter((m) => m.type === 'Utility')
        .map((m) => m.memory.workingSetSize),
    );
    return Math.max(0, ...metrics) / 1024;
  };
  const board = page.locator('[data-testid^="tree-doc:"]', { hasText: 'Leak Views' }).first();
  const sheet = page.locator('[data-testid^="tree-doc:"]', { hasText: 'Root' }).first();
  const heaps: number[] = [];
  const engines: number[] = [];
  for (let round = 0; round < 25; round += 1) {
    // The board with the design rules check, the rules and the 3D view.
    await board.dblclick();
    await expect(page.locator('[data-testid="viewer-canvas"]').first()).toBeVisible();
    await page.getByTestId('board-drc').click();
    await expect(page.getByTestId('drc-summary')).toBeVisible();
    await page.getByTestId('board-drc').click();
    await page.getByTestId('board-rules').click();
    const rules = page.getByTestId('rules-dialog');
    await expect(rules).toBeVisible();
    await rules.getByRole('button', { name: 'Cancel' }).click();
    await page.getByTestId('viewer-open-3d').click();
    await expect(page.getByTestId('view3d-canvas')).toBeVisible();
    // The sheet and its comparison with the last save.
    await sheet.dblclick();
    await expect(page.locator('[data-testid="viewer-canvas"]').first()).toBeVisible();
    await page.getByTestId('open-palette').click();
    await page.getByTestId('command-input').fill('compare versions');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('compare-canvas')).toHaveAttribute('data-ready', 'true');
    for (let i = 0; i < 8; i += 1) {
      const close = page.locator('[data-testid^="tab-close"]').first();
      if ((await close.count()) === 0) break;
      await close.click();
    }
    if (round % 5 === 4) {
      heaps.push(await heap());
      engines.push(await engine());
    }
  }
  await launched.close();
  const grew = (list: number[]): number => (list.at(-1) ?? 0) - (list[0] ?? 0);
  const show = (list: number[]): string => list.map((v) => v.toFixed(1)).join(' → ');
  expect(grew(heaps), `window heap ${show(heaps)} MB`).toBeLessThan(3);
  // The engine keeps a cache per open document (scenes, the last DRC);
  // closing them must give the memory back.
  expect(grew(engines), `engine ${show(engines)} MB`).toBeLessThan(40);
});
