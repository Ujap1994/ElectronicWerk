/**
 * Power distribution in the running app, on the synthetic power board
 * (made with `ewerk synth power`): the voltage drop of +5V with the loads
 * entered in the dialog, a track that is too thin, the picture of the drop,
 * the setting kept with the board, and the ground pour.
 */
import { execFileSync } from 'node:child_process';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

import { expect, test, type Page } from '@playwright/test';

import { APP_DIR, launchApp, queueDialogAnswer, type LaunchedApp } from './fixtures';
import { boardTool, settle } from './viewer-helpers';

const REPO = resolve(APP_DIR, '../..');

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

/** `cargo` from the PATH or the default installation, if any. */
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

async function load(page: Page, pad: string, milliamperes: number): Promise<void> {
  const input = page.getByTestId(`power-load-${pad}`);
  await input.fill(String(milliamperes));
  await input.press('Enter');
}

test('shows the voltage drop of a supply net and the copper that carries too much', async () => {
  test.setTimeout(240_000);
  const cargo = findCargo();
  test.skip(cargo === null, 'needs cargo to make the synthetic design');
  launched = await launchApp();
  const { page, projectsDir, app } = launched;
  await page.setViewportSize({ width: 1400, height: 900 });
  const folder = join(projectsDir, 'Power');
  execFileSync(cargo ?? 'cargo', ['run', '-q', '-p', 'ew-cli', '--', 'synth', 'power', folder], {
    cwd: REPO,
    stdio: 'pipe',
  });
  await queueDialogAnswer(app, join(folder, 'Power demo.ewproj'));
  await page.getByTestId('open-project').click();
  await expect(page.getByTestId('project-title')).toHaveText('Power demo');
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Board' }).first().dblclick();
  await settle(page);

  // +5V comes first, fed by the connector at 5 V (from the net name).
  await boardTool(page, 'board-power');
  const dialog = page.getByTestId('power-dialog');
  await expect(dialog).toBeVisible();
  await expect(page.getByTestId('power-net')).toHaveValue('+5V');
  await expect(page.getByTestId('power-source')).toHaveValue('J1.1');
  await expect(page.getByTestId('power-voltage')).toHaveValue('5');
  await expect(page.getByTestId('power-loads').locator('tbody tr')).toHaveCount(3);
  await load(page, 'U1-1', 300);
  await load(page, 'U2-1', 1500);
  await load(page, 'U3-1', 20);
  await page.getByTestId('power-run').click();

  // U2 sees the largest drop; its 0.5 mm branch is too thin for 1.5 A.
  // The engine of the test runs is a debug build: the analysis takes longer.
  const summary = page.getByTestId('power-summary');
  await expect(summary).toContainText('Largest drop', { timeout: 90_000 });
  await expect(summary).toContainText('U2.1');
  await expect(summary).toContainText('1.82 A');
  await expect(page.getByTestId('power-result-U2-1')).toContainText('4.97');
  // Both tracks of the branch (the diagonal and the end at the pin).
  await expect(page.getByTestId('power-warnings')).toContainText(
    '2 tracks of 0.50 mm carry 1.50 A each',
  );
  await expect(page.getByTestId('power-picture')).toBeVisible();
  await expect(page.getByTestId('power-layer-cu.top')).toBeVisible();

  // The setting stays with the board.
  await page.getByTestId('power-dialog').getByRole('button', { name: 'Close' }).last().click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId('toolbar-undo')).toBeEnabled();
  await boardTool(page, 'board-power');
  await expect(page.getByTestId('power-load-U2-1')).toHaveValue('1500');

  // Show takes the overloaded track to the board.
  await page.getByTestId('power-run').click();
  await page.getByTestId('power-show-0').click({ timeout: 90_000 });
  await expect(dialog).toBeHidden();

  // The ground pour: the ground pins lie above the connector.
  await boardTool(page, 'board-power');
  await page.getByTestId('power-net').selectOption('GND');
  await expect(page.getByTestId('power-source')).toHaveValue('J1.2');
  await load(page, 'U1-4', 300);
  await load(page, 'U2-4', 1500);
  await load(page, 'U3-4', 20);
  await page.getByTestId('power-run').click();
  await expect(page.getByTestId('power-summary')).toContainText('U2.4', { timeout: 90_000 });
  // The ground pin of U2 reaches its via over the same thin track.
  await expect(page.getByTestId('power-warnings')).toContainText('0.50 mm track carries 1.50 A');
  await page.getByTestId('power-layer-cu.bottom').click();
  await expect(page.getByTestId('power-layer-cu.bottom')).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByTestId('power-picture')).toHaveAttribute('alt', /Bottom/u);
  if (process.env['EW_SHOT'] !== undefined) {
    await page.getByTestId('power-dialog').screenshot({ path: process.env['EW_SHOT'] });
  }
});
