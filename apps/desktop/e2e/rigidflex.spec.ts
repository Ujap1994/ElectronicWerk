/**
 * Rigid-flex boards in the running app, on the synthetic rigid-flex board
 * (made with `ewerk synth rigidflex`): the flexible strip is shown on a
 * layer of its own and passes the design rules check; a flexible part drawn
 * over a header finds the copper, holes and part on it.
 */
import { execFileSync } from 'node:child_process';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

import { expect, test } from '@playwright/test';

import { APP_DIR, launchApp, queueDialogAnswer, type LaunchedApp } from './fixtures';
import { boardTool, settle, toScreen, viewerCanvas } from './viewer-helpers';

const REPO = resolve(APP_DIR, '../..');
const MM = 1_000_000;

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

function findCargo(): string | null {
  const installed = join(
    homedir(),
    '.cargo',
    'bin',
    process.platform === 'win32' ? 'cargo.exe' : 'cargo',
  );
  for (const candidate of ['cargo', installed]) {
    try {
      execFileSync(candidate, ['--version'], { stdio: 'ignore' });
      return candidate;
    } catch {
      // Try the next one.
    }
  }
  return null;
}

test('checks the flexible parts of a rigid-flex board', async () => {
  test.setTimeout(240_000);
  const cargo = findCargo();
  test.skip(cargo === null, 'needs cargo to make the synthetic design');
  launched = await launchApp();
  const { page, projectsDir, app } = launched;
  await page.setViewportSize({ width: 1400, height: 900 });
  const folder = join(projectsDir, 'Rigid-flex');
  execFileSync(
    cargo ?? 'cargo',
    ['run', '-q', '-p', 'ew-cli', '--', 'synth', 'rigidflex', folder],
    {
      cwd: REPO,
      stdio: 'pipe',
    },
  );
  await queueDialogAnswer(app, join(folder, 'Rigid-flex demo.ewproj'));
  await page.getByTestId('open-project').click();
  await expect(page.getByTestId('project-title')).toHaveText('Rigid-flex demo');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Board$/u })
    .dblclick();
  await settle(page);

  // The strip passes: its tracks run on its own layers, without corners.
  await page.getByTestId('board-drc').click();
  await expect(page.getByTestId('drc-panel')).toBeVisible();
  await expect(page.locator('[data-testid^="drc-finding-flex-"]')).toHaveCount(0);

  // A flexible part over the header J1 (x 10 mm) of the left rigid part.
  await boardTool(page, 'board-flex');
  const canvas = viewerCanvas(page);
  for (const [x, y] of [
    [6, 2],
    [14, 2],
    [14, 28],
    [6, 28],
  ] as const) {
    const [sx, sy] = await toScreen(canvas, [x * MM, y * MM]);
    await page.mouse.click(sx, sy);
  }
  await page.keyboard.press('Enter');
  const dialog = page.getByTestId('zone-dialog');
  await expect(dialog).toContainText('Flexible part');
  // The inner layers by default.
  await expect(page.getByTestId('zone-layer-cu.in1')).toBeChecked();
  await expect(page.getByTestId('zone-layer-cu.top')).not.toBeChecked();
  await expect(page.getByTestId('zone-flex-thickness')).toHaveValue(/0[.,]12/u);
  await page.getByTestId('zone-save').click();
  await expect(dialog).toBeHidden();

  // The header's pads on the outer layers, its holes and the part itself.
  await expect(page.getByTestId('drc-finding-flex-layer').first()).toBeVisible();
  await expect(page.getByTestId('drc-finding-flex-hole').first()).toBeVisible();
  await expect(page.getByTestId('drc-finding-flex-part')).toContainText('J1');
  await expect(page.getByTestId('toolbar-undo')).toHaveAttribute('title', /flexible part/iu);
});
