/**
 * Generates the screenshots used in the documentation (docs/public/screenshots).
 * Run with `npm run docs:screenshots` after building the app. Only synthetic
 * demo data is shown, so the images are safe to publish.
 */
import {
  appendFileSync,
  cpSync,
  mkdtempSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { execFile, execFileSync } from 'node:child_process';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

import { expect, test, type Locator, type Page } from '@playwright/test';

import {
  APP_VERSION,
  createProjectWithWizard,
  fakeRelease,
  killHard,
  launchApp,
  queueDialogAnswer,
  type LaunchedApp,
  type LaunchOptions,
  openHtmlWindow,
} from '../fixtures';
import { startFakeGithub, type FakeGithub } from '../../test/github-server';
import { startSupplierServer } from '../supplier-server';
import { commitAll } from '../git-helpers';
import { auditPage } from './ui-audit';
import {
  boardTool,
  openDocument,
  settle,
  toScreen,
  type Point,
  viewerCanvas,
  zoomAt,
} from '../viewer-helpers';

/** A tidy, anonymous project folder for the screenshots. */
const PROJECTS = '/tmp/ElectronicWerk/Projects';

/** `EW_UI_AUDIT=<folder>`: check every screen for cut-off controls instead. */
const AUDIT = process.env['EW_UI_AUDIT'] ?? '';
/** `EW_UI_SCALE=1.25`: the audit also checks every screen with display scaling. */
const SCALE = Number(process.env['EW_UI_SCALE'] ?? '0');
const OUT =
  AUDIT === '' ? resolve(import.meta.dirname, '../../../../docs/public/screenshots') : AUDIT;
mkdirSync(OUT, { recursive: true });

const DEMO_NOTES = [
  '## Added',
  '',
  '- **KiCad import:** open KiCad projects as ElectronicWerk projects',
  '- Import report with everything that could not be mapped',
  '- Netlist import (KiCad and CSV)',
  '',
  '## Fixed',
  '',
  '- The layer panel remembers collapsed groups',
].join('\n');

/** A fictitious next release for the update notice. */
const NEXT_VERSION = (() => {
  const [major = 0, minor = 0] = APP_VERSION.split('.').map(Number);
  return `${String(major)}.${String(minor + 1)}.0`;
})();

async function start(options: LaunchOptions = {}): Promise<LaunchedApp> {
  // The 3D views show the models of a local KiCad installation, if any.
  const launched = await launchApp({ projectsDir: PROJECTS, kicadModels: true, ...options });
  await launched.page.setViewportSize({ width: 1280, height: 800 });
  await expect(launched.page.getByTestId('engine-status')).toHaveAttribute('data-state', 'ready');
  return launched;
}

async function shoot(target: Page | Locator, name: string): Promise<void> {
  if (AUDIT !== '') {
    await auditScreen('page' in target ? target.page() : target, name);
  }
  await target.screenshot({ path: join(OUT, `${name}.png`), scale: 'css', animations: 'disabled' });
}

/** Checks the screen in English and German and keeps a German picture. */
async function auditScreen(page: Page, name: string): Promise<void> {
  const setLanguage = async (language: 'en' | 'de'): Promise<void> => {
    await page.evaluate(async (value) => {
      await (
        globalThis as unknown as {
          ew: { settings: { set: (patch: object) => Promise<unknown> } };
        }
      ).ew.settings.set({ language: value });
    }, language);
    await page.waitForTimeout(250);
  };
  const english = await auditPage(page);
  if (SCALE > 1) {
    // Display scaling: the same window shows fewer CSS pixels.
    const cdp = await page.context().newCDPSession(page);
    const size = await page.evaluate(() => [window.innerWidth, window.innerHeight]);
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: Math.round((size[0] ?? 1280) / SCALE),
      height: Math.round((size[1] ?? 800) / SCALE),
      deviceScaleFactor: SCALE,
      mobile: false,
    });
    await page.waitForTimeout(300);
    const scaled = await auditPage(page);
    await cdp.send('Emulation.clearDeviceMetricsOverride');
    await cdp.detach();
    await page.waitForTimeout(150);
    appendFileSync(
      join(OUT, 'audit.jsonl'),
      scaled
        .filter((f) => f.kind !== 'contrast' && f.kind !== 'name')
        .map((f) => `${JSON.stringify({ shot: name, language: `en@${String(SCALE)}`, ...f })}\n`)
        .join(''),
    );
  }
  // Switching the language ends a placement or a drag in progress.
  if (/place|drag|route|draw|move/u.test(name)) {
    appendFileSync(
      join(OUT, 'audit.jsonl'),
      english.map((f) => `${JSON.stringify({ shot: name, language: 'en', ...f })}\n`).join(''),
    );
    return;
  }
  await setLanguage('de');
  const german = await auditPage(page);
  await page.screenshot({
    path: join(OUT, `${name}-de.png`),
    scale: 'css',
    animations: 'disabled',
  });
  await setLanguage('en');
  const lines = [
    ...english.map((finding) => ({ shot: name, language: 'en', ...finding })),
    ...german.map((finding) => ({ shot: name, language: 'de', ...finding })),
  ].map((line) => `${JSON.stringify(line)}\n`);
  appendFileSync(join(OUT, 'audit.jsonl'), lines.join(''));
}

// An audit goes on after a failing scenario.
test.describe.configure({ mode: AUDIT === '' ? 'serial' : 'default' });

test('start screen', async () => {
  for (const theme of ['light', 'dark'] as const) {
    const { page, close } = await start({ settings: { theme } });
    await shoot(page, `start-screen-${theme}`);
    await shoot(page.locator('.status-bar'), `status-bar-${theme}`);
    await close();
  }
  const german = await start({ settings: { theme: 'light', language: 'de' } });
  await shoot(german.page, 'start-screen-german');
  await german.close();
});

test('settings dialog', async () => {
  const { page, close } = await start({ settings: { theme: 'light' } });
  await page.getByTestId('open-settings').click();
  await shoot(page, 'settings-window');
  await shoot(page.getByTestId('settings-dialog'), 'settings-dialog');
  await page.getByTestId('setting-language').focus();
  await close();

  const skipped = await start({
    settings: { theme: 'light', updates: { skippedVersion: '0.2.0' } },
  });
  await skipped.page.getByTestId('open-settings').click();
  await shoot(skipped.page.getByTestId('settings-dialog'), 'settings-dialog-skipped');
  await skipped.close();
});

test('command palette', async () => {
  const { page, close } = await start({ settings: { theme: 'light' } });
  await page.getByTestId('open-palette').click();
  await shoot(page, 'command-palette-all');
  await page.getByTestId('command-input').fill('appearance');
  await shoot(page.getByTestId('command-palette'), 'command-palette-search');
  await page.getByTestId('command-input').fill('xyz');
  await shoot(page.getByTestId('command-palette'), 'command-palette-empty');
  await close();
});

test('update notice', async () => {
  for (const theme of ['light', 'dark'] as const) {
    const { page, close } = await start({
      settings: { theme },
      updateFeed: fakeRelease(NEXT_VERSION, DEMO_NOTES),
    });
    await expect(page.getByTestId('update-dialog')).toBeVisible();
    await shoot(page, `update-available-window-${theme}`);
    await shoot(page.getByTestId('update-dialog'), `update-available-${theme}`);
    await close();
  }

  const upToDate = await start({
    settings: { theme: 'light' },
    updateFeed: fakeRelease(APP_VERSION),
  });
  await upToDate.page.getByTestId('open-settings').click();
  await upToDate.page.getByTestId('check-updates-now').click();
  await expect(upToDate.page.getByTestId('update-dialog')).toContainText('latest version');
  await shoot(upToDate.page.getByTestId('update-dialog'), 'update-up-to-date');
  await upToDate.close();

  const failed = await start({ settings: { theme: 'light' }, updateFeed: '{ offline' });
  await failed.page.getByTestId('open-settings').click();
  await failed.page.getByTestId('check-updates-now').click();
  await expect(failed.page.getByTestId('update-dialog')).toContainText('failed');
  await shoot(failed.page.getByTestId('update-dialog'), 'update-error');
  await failed.close();
});

test('engine restart notice', async () => {
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await app.evaluate(() => {
    const hooks = (globalThis as { __ewTest?: { engine: { crashForTest: () => void } } }).__ewTest;
    hooks?.engine.crashForTest();
  });
  await expect(page.getByTestId('engine-restarted')).toBeVisible();
  await expect(page.getByTestId('engine-status')).toHaveAttribute('data-state', 'ready');
  await shoot(page, 'engine-restarted');
  await close();
});

// --- Projects (M1) ------------------------------------------------------------

async function createDemo(page: Page, name: string, template = 'demo'): Promise<void> {
  await page.getByTestId('new-project').click();
  await page.getByTestId('wizard-name').fill(name);
  await page.getByTestId('wizard-next').click();
  await page.getByTestId(`template-${template}`).click();
  await page.getByTestId('wizard-create').click();
  await page.getByTestId('workspace').waitFor();
}

function freshProjects(): void {
  rmSync(PROJECTS, { recursive: true, force: true });
  mkdirSync(PROJECTS, { recursive: true });
}

test('new project wizard', async () => {
  freshProjects();
  const { page, close } = await start({ settings: { theme: 'light' } });
  await page.getByTestId('new-project').click();
  await page.getByTestId('wizard-name').fill('LED Blinker');
  await shoot(page.getByTestId('wizard'), 'wizard-project');
  await page.getByTestId('wizard-next').click();
  await page.getByTestId('template-board-2l').click();
  await shoot(page.getByTestId('wizard'), 'wizard-template');
  await page.getByTestId('wizard-next').click();
  await page.getByTestId('board-width').fill('80');
  await page.getByTestId('board-height').fill('50');
  await shoot(page.getByTestId('wizard'), 'wizard-board');
  await page.getByTestId('board-height').fill('2');
  await shoot(page.getByTestId('wizard'), 'wizard-board-error');
  await close();
});

test('project workspace', async () => {
  freshProjects();
  for (const theme of ['light', 'dark'] as const) {
    const { page, close } = await start({ settings: { theme } });
    await createDemo(page, theme === 'light' ? 'Demo Board' : 'Demo Board Dark');
    await shoot(page, `workspace-${theme}`);
    await close();
  }
  const german = await start({ settings: { theme: 'light', language: 'de' } });
  await createDemo(german.page, 'Demo Platine');
  await shoot(german.page, 'workspace-german');
  await german.close();
});

test('project overview, variables and history', async () => {
  freshProjects();
  const { page, close } = await start({ settings: { theme: 'light' } });
  await createDemo(page, 'Sensor Node', 'board-4l');
  const revision = page.getByTestId('project-revision');
  await revision.fill('B');
  await revision.press('Enter');
  await page.getByTestId('variable-new-name').fill('AUTHOR');
  await page.getByTestId('variable-new-value').fill('Hardware Lab');
  await page.getByTestId('variable-add').click();
  await expect(page.getByTestId('variable-AUTHOR')).toBeVisible();
  await page.getByTestId('variable-new-name').fill('PCB_HOUSE');
  await page.getByTestId('variable-new-value').fill('Any Fab Ltd.');
  await page.getByTestId('variable-add').click();
  await expect(page.getByTestId('variable-PCB_HOUSE')).toBeVisible();
  await shoot(page.getByTestId('details'), 'project-overview');
  await shoot(page.getByTestId('variables'), 'project-variables');
  await shoot(page.locator('.toolbar'), 'toolbar-dirty');
  await page.getByTestId('toolbar-undo').hover();
  await shoot(page, 'toolbar-undo-tooltip');
  await page.getByTestId('toolbar-save').click();
  await expect(page.getByTestId('dirty-indicator')).toHaveText('All changes saved');
  await shoot(page.locator('.toolbar'), 'toolbar-saved');
  await shoot(page.locator('.status-bar'), 'status-bar-project');
  await close();
});

test('project tree and documents', async () => {
  freshProjects();
  const { page, close } = await start({ settings: { theme: 'light' } });
  await createDemo(page, 'Audio Amp', 'board-2l');
  const root = page.getByTestId(/^tree-doc:/u).filter({ hasText: 'Root' });
  await root.click();
  await page
    .getByTestId(/^tree-actions-doc:/u)
    .first()
    .click();
  await shoot(page, 'tree-menu');
  await page.getByTestId('menu-add-sub-sheet').click();
  await page.getByTestId('tree-rename').fill('Power Supply');
  await shoot(page.locator('.workspace__sidebar'), 'tree-rename');
  await page.getByTestId('tree-rename').press('Enter');
  await page
    .getByTestId(/^tree-doc:/u)
    .filter({ hasText: 'Root' })
    .click();
  await page
    .getByTestId(/^tree-actions-doc:/u)
    .first()
    .click();
  await page.getByTestId('menu-add-sub-sheet').click();
  await page.getByTestId('tree-rename').fill('Amplifier');
  await page.getByTestId('tree-rename').press('Enter');
  await shoot(page.locator('.workspace__sidebar'), 'tree-hierarchy');

  await page
    .getByTestId(/^tree-doc:/u)
    .filter({ hasText: 'Power Supply' })
    .click();
  await shoot(page.getByTestId('details'), 'details-schematic');
  await page
    .getByTestId(/^tree-doc:/u)
    .filter({ hasText: 'Audio Amp' })
    .click();
  await expect(page.getByTestId('stackup')).toBeVisible();
  await shoot(page.getByTestId('details'), 'details-pcb');
  await page
    .getByTestId(/^tree-doc:/u)
    .filter({ hasText: 'Design rules' })
    .click();
  await expect(page.getByTestId('net-classes')).toBeVisible();
  await shoot(page.getByTestId('details'), 'details-rules');
  await page
    .getByTestId(/^tree-doc:/u)
    .filter({ hasText: 'Fabrication' })
    .click();
  await expect(page.getByTestId('outputs')).toBeVisible();
  await shoot(page.getByTestId('details'), 'details-output-job');

  await page
    .getByTestId(/^tree-doc:/u)
    .filter({ hasText: 'Amplifier' })
    .click();
  await page.keyboard.press('Delete');
  await shoot(page.getByTestId('remove-dialog'), 'remove-dialog');
  await page.getByTestId('confirm-yes').click();

  await page.getByTestId('toolbar-validate').click();
  await expect(page.getByTestId('validation-summary')).toBeVisible();
  await shoot(page.getByTestId('validation-dialog'), 'validation-ok');
  await page.keyboard.press('Escape');

  await page.getByTestId('toolbar-close').click();
  await expect(page.getByTestId('close-dialog')).toBeVisible();
  await shoot(page.getByTestId('close-dialog'), 'close-dialog');
  await page.getByTestId('close-save').click();
  await expect(page.getByTestId('recent-list')).toBeVisible();
  await close();
});

test('validation with problems', async () => {
  freshProjects();
  const { page, close } = await start({ settings: { theme: 'light' } });
  await createDemo(page, 'Broken Example', 'empty');
  await page.getByTestId(/^tree-actions-group:schematics$/u).click();
  await page.getByTestId('menu-add-schematics').click();
  await page.getByTestId('tree-rename').press('Enter');
  await page.getByTestId('toolbar-save').click();
  await expect(page.getByTestId('dirty-indicator')).toHaveText('All changes saved');
  await page.getByTestId('toolbar-close').click();
  await expect(page.getByTestId('recent-list')).toBeVisible();

  // Problems a hand edit could introduce: variables the UI would refuse.
  const file = join(PROJECTS, 'Broken Example', 'Broken Example.ewproj');
  const manifest = JSON.parse(readFileSync(file, 'utf8')) as Record<string, unknown>;
  manifest['variables'] = { REVISION: 'x', 'bad name': 'y' };
  writeFileSync(file, JSON.stringify(manifest));

  await page.getByTestId('recent-open').first().click();
  await page.getByTestId('toolbar-validate').click();
  await expect(page.getByTestId('validation-summary')).toContainText('warnings');
  await shoot(page.getByTestId('validation-dialog'), 'validation-issues');
  await close();
});

test('recent projects and crash recovery', async () => {
  freshProjects();
  const userDataDir = '/tmp/ElectronicWerk/profile';
  rmSync(userDataDir, { recursive: true, force: true });
  mkdirSync(userDataDir, { recursive: true });
  writeFileSync(
    join(userDataDir, 'settings.json'),
    JSON.stringify({ language: 'en', theme: 'light' }),
  );

  const first = await start({ userDataDir });
  await createDemo(first.page, 'Weather Station', 'board-2l');
  await first.page.getByTestId('toolbar-close').click();
  await createDemo(first.page, 'Robot Controller', 'board-4l');
  const revision = first.page.getByTestId('project-revision');
  await revision.fill('C');
  await revision.press('Enter');
  await first.page.getByTestId('variable-new-name').fill('MOTOR');
  await first.page.getByTestId('variable-new-value').fill('NEMA 17');
  await first.page.getByTestId('variable-add').click();
  await expect(first.page.getByTestId('variable-MOTOR')).toBeVisible();
  await killHard(first.app);

  const second = await start({ userDataDir });
  await expect(second.page.getByTestId('recent-recovery')).toBeVisible();
  await shoot(second.page, 'start-screen-recent');
  await second.page.getByTestId('recent-open').first().click();
  await expect(second.page.getByTestId('recovery-dialog')).toBeVisible();
  await shoot(second.page.getByTestId('recovery-dialog'), 'recovery-dialog');
  await second.page.getByTestId('recovery-restore').click();
  await expect(second.page.getByTestId('notice').last()).toBeVisible();
  await shoot(second.page, 'recovery-restored');

  await second.app.evaluate(() => {
    const hooks = (globalThis as { __ewTest?: { engine: { crashForTest: () => void } } }).__ewTest;
    hooks?.engine.crashForTest();
  });
  await expect(second.page.getByTestId('notice').last()).toContainText('engine restarted');
  await shoot(second.page.getByTestId('notices'), 'engine-restart-restored');

  const archive = join(PROJECTS, 'Robot Controller.zip');
  await queueDialogAnswer(second.app, archive);
  await second.page.getByTestId('toolbar-archive').click();
  await expect(second.page.getByTestId('notice').last()).toContainText('Archive written');
  await shoot(second.page.getByTestId('notices'), 'archive-notice');
  await second.close();
  rmSync(userDataDir, { recursive: true, force: true });
});

// --- 2D viewer ----------------------------------------------------------------

interface DemoBoard {
  footprints: {
    designator: string;
    at: Point;
    rotation?: number;
    side?: string;
    pads: { at: Point }[];
  }[];
}

function readBoard(project: string): DemoBoard {
  const dir = join(PROJECTS, project, 'pcb');
  const file = readdirSync(dir).find((name) => name.endsWith('.ewpcb')) ?? '';
  return JSON.parse(readFileSync(join(dir, file), 'utf8')) as DemoBoard;
}

test('board viewer', async () => {
  freshProjects();
  const { page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await createDemo(page, 'Demo Board');
  const canvas = await openDocument(page, 'Demo Board');
  await shoot(page, 'viewer-board');

  // A footprint near the centre, zoomed in, with a pad selected.
  const board = readBoard('Demo Board');
  const fp =
    board.footprints.find((entry) => entry.designator === 'U8') ??
    board.footprints.find((entry) => (entry.side ?? 'top') === 'top' && !entry.rotation);
  const pad = fp?.pads[0];
  // Pad position: mirrored on the bottom side, rotated with the footprint.
  const local = pad?.at ?? [0, 0];
  const lx = fp?.side === 'bottom' ? -local[0] : local[0];
  const angle = ((fp?.rotation ?? 0) * Math.PI) / 180;
  const at: Point = [
    (fp?.at[0] ?? 0) + lx * Math.cos(angle) - local[1] * Math.sin(angle),
    (fp?.at[1] ?? 0) + lx * Math.sin(angle) + local[1] * Math.cos(angle),
  ];
  await zoomAt(page, [fp?.at[0] ?? 0, fp?.at[1] ?? 0], 7);
  const [px, py] = await toScreen(canvas, at);
  await page.mouse.click(px, py);
  await page.mouse.move(px + 160, py + 40);
  await expect(page.getByTestId('inspector-title')).toContainText(fp?.designator ?? '');
  await settle(page);
  await shoot(page, 'viewer-pad-selected');
  await shoot(page.getByTestId('inspector'), 'viewer-inspector');

  // Box selection while dragging (right to left: crossing).
  await page.keyboard.press('Home');
  await settle(page);
  const box = await canvas.boundingBox();
  if (box === null) {
    throw new Error('no canvas');
  }
  await page.mouse.move(box.x + box.width * 0.62, box.y + box.height * 0.3);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.4, box.y + box.height * 0.55, { steps: 6 });
  await shoot(page.locator('.viewer__main'), 'viewer-box-selection');
  await page.mouse.up();
  await expect(page.getByTestId('inspector-title')).toContainText('objects selected');
  await shoot(page, 'viewer-multiple-selected');

  // Lasso.
  await page.keyboard.press('Escape');
  await page.getByTestId('viewer-tool-lasso').click();
  const lasso: Point[] = [
    [0.3, 0.35],
    [0.45, 0.25],
    [0.6, 0.35],
    [0.58, 0.6],
    [0.4, 0.68],
    [0.28, 0.55],
    [0.31, 0.4],
  ];
  const [first] = lasso;
  await page.mouse.move(
    box.x + box.width * (first?.[0] ?? 0),
    box.y + box.height * (first?.[1] ?? 0),
  );
  await page.mouse.down();
  for (const [fx, fy] of lasso.slice(1)) {
    await page.mouse.move(box.x + box.width * fx, box.y + box.height * fy, { steps: 5 });
  }
  await shoot(page.locator('.viewer__main'), 'viewer-lasso');
  await page.mouse.up();
  await page.getByTestId('viewer-tool-box').click();
  await canvas.focus();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('inspector')).toContainText('Click an object');

  // Layers: panel, active bottom copper with high contrast, bottom view.
  await shoot(page.locator('.viewer-panel').first(), 'viewer-layers');
  await page.getByTestId('layer-activate-cu.bottom').click();
  await page.getByTestId('viewer-high-contrast').click();
  await page.mouse.move(box.x + box.width - 4, box.y + 4);
  await settle(page);
  await shoot(page, 'viewer-high-contrast');
  await page.getByTestId('viewer-high-contrast').click();
  await page.getByTestId('layer-activate-cu.top').click();
  await page.getByTestId('viewer-flip').click();
  await settle(page);
  await shoot(page, 'viewer-bottom-view');
  await close();

  const dark = await start({ settings: { theme: 'dark' } });
  await dark.page.setViewportSize({ width: 1400, height: 860 });
  await queueDialogAnswer(dark.app, join(PROJECTS, 'Demo Board', 'Demo Board.ewproj'));
  await dark.page.getByTestId('open-project').click();
  await dark.page.getByTestId('workspace').waitFor();
  await openDocument(dark.page, 'Demo Board');
  await shoot(dark.page, 'viewer-board-dark');
  await dark.close();
});

test('sheet viewer', async () => {
  freshProjects();
  for (const theme of ['light', 'dark'] as const) {
    const { page, close } = await start({ settings: { theme } });
    await page.setViewportSize({ width: 1400, height: 860 });
    await createDemo(page, theme === 'light' ? 'Demo Board' : 'Demo Board Dark');
    await openDocument(page, 'Root');
    await shoot(page, `viewer-sheet-${theme}`);
    if (theme === 'light') {
      const sheetDir = join(PROJECTS, 'Demo Board', 'schematics');
      const file = readdirSync(sheetDir).find((name) => name.endsWith('.ewsch')) ?? '';
      const sheet = JSON.parse(readFileSync(join(sheetDir, file), 'utf8')) as {
        symbols: { designator: string; at: Point }[];
      };
      const symbol = sheet.symbols.find((entry) => entry.designator === 'U2') ?? sheet.symbols[0];
      await zoomAt(page, symbol?.at ?? [0, 0], 6);
      const [sx, sy] = await toScreen(viewerCanvas(page), symbol?.at ?? [0, 0]);
      await page.mouse.click(sx, sy);
      await page.mouse.move(sx + 220, sy - 120);
      await expect(page.getByTestId('inspector-title')).toContainText('Symbol');
      await settle(page);
      await shoot(page, 'viewer-sheet-symbol');
      await shoot(page.locator('.viewer-panel').first(), 'viewer-sheet-display');
    }
    await close();
  }
});

// --- KiCad import -------------------------------------------------------------

const KICAD_FIXTURE = resolve(
  import.meta.dirname,
  '../../../../crates/ew-kicad/tests/fixtures/blinky',
);

test('kicad import', async () => {
  freshProjects();
  // A copy next to the projects, so the dialog shows a neutral path.
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await shoot(page.locator('.start__actions'), 'import-start-action');
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await expect(page.getByTestId('kicad-import-target')).toContainText('Blinky');
  await shoot(page.getByTestId('kicad-import-dialog'), 'import-dialog');
  await page.getByTestId('kicad-import-start').click();
  await expect(page.getByTestId('import-report')).toBeVisible();
  await shoot(page.getByTestId('import-report'), 'import-report');
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await shoot(page, 'import-workspace');

  // The imported board and sheet in the viewer.
  const boardRow = page.locator('[data-testid^="tree-doc:"]').filter({ hasText: /^Blinky$/u });
  const sheetRow = page.locator('[data-testid^="tree-doc:"]').filter({ hasText: 'Top sheet' });
  await boardRow.dblclick();
  await settle(page);
  await shoot(page, 'import-board');
  await page.getByTestId('tab-details').click();
  await sheetRow.dblclick();
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'schematic');
  await settle(page);
  // Zoom in on the circuit (Ctrl + wheel zooms around the pointer).
  await page.mouse.move(682, 407);
  await page.keyboard.down('Control');
  await page.mouse.wheel(0, -46);
  await page.keyboard.up('Control');
  await page.mouse.move(150, 700);
  await settle(page);
  await shoot(page, 'import-sheet');

  // Netlists: the context menu, a matching and a changed netlist.
  await page.getByTestId('tab-details').click();
  await boardRow.click({ button: 'right' });
  await page.screenshot({
    path: join(OUT, 'netlist-menu.png'),
    clip: { x: 0, y: 40, width: 480, height: 480 },
  });
  await queueDialogAnswer(app, join(kicad, 'blinky.net'));
  await page.getByRole('menuitem', { name: 'Import netlist…' }).click();
  await expect(page.getByTestId('netlist-summary')).toBeVisible();
  await shoot(page.getByTestId('netlist-dialog'), 'netlist-match');
  await page
    .getByTestId('netlist-dialog')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const changed = join(PROJECTS, 'blinky-changed.csv');
  writeFileSync(
    changed,
    readFileSync(join(kicad, 'blinky-netlist.csv'), 'utf8')
      .replace('/LED_A;D1;2', '/LED_B;D1;2')
      .replace('/DIS;R2;1', '/TRIG;R2;1'),
  );
  await queueDialogAnswer(app, changed);
  await boardRow.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Import netlist…' }).click();
  await expect(page.getByTestId('netlist-differences')).toBeVisible();
  await shoot(page.getByTestId('netlist-dialog'), 'netlist-differences');
  await page
    .getByTestId('netlist-dialog')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await page.locator('[data-testid="tree-group:libraries"]').click({ button: 'right' });
  await page.screenshot({
    path: join(OUT, 'library-import-menu.png'),
    clip: { x: 0, y: 40, width: 480, height: 480 },
  });
  await page.keyboard.press('Escape');
  await close();
});

// --- Library manager ----------------------------------------------------------

const LIBRARY_FIXTURES = resolve(
  import.meta.dirname,
  '../../../../crates/ew-library/tests/fixtures',
);

/** A library release of the synthetic demo library, made with `ewerk`. */
function demoLibraryRelease(): string {
  const work = '/tmp/ElectronicWerk/LibraryRelease';
  rmSync(work, { recursive: true, force: true });
  const repo = resolve(import.meta.dirname, '../../../..');
  const cargo = join(homedir(), '.cargo', 'bin', 'cargo');
  const ewerk = (...args: string[]): void => {
    execFileSync(cargo, ['run', '-q', '-p', 'ew-cli', '--', 'library', ...args], { cwd: repo });
  };
  ewerk(
    'build',
    '--kicad',
    join(LIBRARY_FIXTURES, 'kicad'),
    '--meshes',
    join(LIBRARY_FIXTURES, 'meshes'),
    '--version',
    'demo',
    '--dir',
    join(work, 'built'),
  );
  ewerk(
    'pack',
    join(work, 'feed'),
    '--prefix',
    'ewerk-library-demo',
    '--name',
    'Demo library',
    '--version',
    'demo',
    '--dir',
    join(work, 'built'),
  );
  return join(work, 'feed');
}

test('library manager', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const { page, close } = await start({
    settings: { theme: 'light' },
    libraryFeed: demoLibraryRelease(),
  });
  await page.setViewportSize({ width: 1400, height: 860 });
  await shoot(page.locator('.start__actions'), 'library-start-action');

  // Setting up: download (here from the demo release) or build locally.
  await page.getByTestId('library').click();
  await expect(page.getByTestId('library-setup')).toContainText('Demo library');
  await shoot(page, 'library-setup');
  await page.getByTestId('library-download').click();
  await expect(page.getByTestId('library-manager')).toHaveAttribute('data-installed', 'true');

  // Browsing and searching.
  await page.getByTestId('library-kind-footprint').click();
  await page.getByTestId('library-search').fill('0805');
  await page.locator('.library-row[data-name="Demo:R_0805"]').click();
  await expect(page.getByTestId('library-preview')).toHaveAttribute('data-state', 'ready');
  await page.mouse.move(10, 840);
  await page.waitForTimeout(300);
  await shoot(page, 'library-footprint');
  await page.getByTestId('library-tab-3d').click();
  await expect(page.getByTestId('library-model')).toHaveAttribute('data-state', 'ready', {
    timeout: 60_000,
  });
  await page.waitForTimeout(500);
  await shoot(page, 'library-footprint-3d');
  await shoot(page.locator('.library-filters'), 'library-filters');

  await page.getByTestId('library-kind-symbol').click();
  await page.getByTestId('library-search').fill('demo semi');
  await page.locator('.library-row[data-name="Demo:LM_A"]').click();
  await expect(page.getByTestId('library-preview')).toHaveAttribute('data-state', 'ready');
  await page.waitForTimeout(300);
  await shoot(page, 'library-symbol');

  await page.getByTestId('library-kind-model').click();
  await page.getByTestId('library-search').fill('');
  await page.locator('.library-row[data-name="Demo:SOIC-8"]').click();
  await expect(page.getByTestId('library-model')).toHaveAttribute('data-state', 'ready', {
    timeout: 60_000,
  });
  await page.waitForTimeout(500);
  await shoot(page, 'library-model');

  // Reviewing duplicates.
  await page.getByTestId('library-tab-duplicates').click();
  await page.getByTestId('duplicates-kind').selectOption('footprint');
  await page.locator('[data-testid="duplicates-list"] .vlist__row').first().click();
  await expect(page.getByTestId('duplicate-preview').first()).toHaveAttribute(
    'data-state',
    'ready',
  );
  await page.waitForTimeout(500);
  await shoot(page, 'library-duplicates');
  await page.getByTestId('duplicates-kind').selectOption('model');
  await page.locator('[data-testid="duplicates-list"] .vlist__row').first().click();
  await expect(page.getByTestId('library-model').first()).toHaveAttribute('data-state', 'ready', {
    timeout: 60_000,
  });
  await page.waitForTimeout(800);
  await shoot(page, 'library-duplicates-3d');

  await page.getByTestId('library-info-button').click();
  await shoot(page.getByTestId('library-info'), 'library-info');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');

  // Adding a part to the project library.
  await page.getByTestId('new-project').click();
  await page.getByTestId('wizard-name').fill('Library Demo');
  await page.getByTestId('wizard-next').click();
  await page.getByTestId('template-board-2l').click();
  await page.getByTestId('wizard-create').click();
  await page.getByTestId('workspace').waitFor();
  await shoot(page.locator('.toolbar'), 'library-toolbar');
  await page.getByTestId('toolbar-library').click();
  await page.getByTestId('library-tab-browse').click();
  await page.getByTestId('library-kind-symbol').click();
  await page.getByTestId('library-search').fill('LM_B');
  await page.locator('.library-row[data-name="Demo:LM_B"]').click();
  await expect(page.getByTestId('library-preview')).toHaveAttribute('data-state', 'ready');
  await page.getByTestId('library-add').click();
  await expect(page.getByTestId('notice').last()).toContainText('Added 1 symbol');
  await page.waitForTimeout(300);
  await shoot(page, 'library-add');
  await close();
});

// --- Schematic editor ---------------------------------------------------------

const MM = 1_000_000;

/** Moves the mouse to a design point (nanometres). */
async function pointAt(page: Page, at: Point): Promise<Point> {
  const [x, y] = await toScreen(viewerCanvas(page), at);
  await page.mouse.move(x, y);
  return [x, y];
}

async function clickPoint(page: Page, at: Point): Promise<void> {
  const [x, y] = await pointAt(page, at);
  await page.mouse.click(x, y);
}

/** Waits until the last edit is drawn (the undo button names it). */
async function edited(page: Page, label: RegExp): Promise<void> {
  await expect(page.getByTestId('toolbar-undo')).toHaveAttribute('title', label);
  await settle(page);
}

async function placeSymbol(page: Page, name: string, at: Point): Promise<void> {
  await viewerCanvas(page).focus();
  await page.keyboard.press('a');
  await page.getByTestId('chooser-search').fill(name);
  await page.getByTestId(`chooser-item-${name}`).click();
  await page.getByTestId('chooser-place').click();
  await clickPoint(page, at);
  await expect(page.getByTestId('property-designator')).toBeVisible();
  await page.keyboard.press('Escape');
}

/** Pans so that a design point is in the middle of the drawing area. */
async function centerOn(page: Page, at: Point): Promise<void> {
  const box = await viewerCanvas(page).boundingBox();
  await pointAt(page, at);
  await page.mouse.down({ button: 'middle' });
  await page.mouse.move(
    (box?.x ?? 0) + (box?.width ?? 0) / 2,
    (box?.y ?? 0) + (box?.height ?? 0) / 2,
    {
      steps: 6,
    },
  );
  await page.mouse.up({ button: 'middle' });
  await settle(page);
}

async function answer(page: Page, text: string): Promise<void> {
  await page.getByTestId('editor-prompt-input').fill(text);
  await page.getByTestId('editor-prompt-input').press('Enter');
}

test('schematic editor', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await page.locator('[data-testid^="tree-doc:"]').filter({ hasText: 'Top sheet' }).dblclick();
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'schematic');
  await settle(page);
  await page.mouse.move(700, 840);
  await shoot(page, 'schematic-editor');
  await shoot(page.getByTestId('tool-palette'), 'schematic-tools');

  // The symbol chooser.
  await viewerCanvas(page).focus();
  await page.keyboard.press('a');
  await page.getByTestId('chooser-search').fill('Device');
  await page.getByTestId('chooser-item-Device:R').click();
  await expect(page.getByTestId('symbol-preview')).toBeVisible();
  await shoot(page.getByTestId('symbol-chooser'), 'schematic-chooser');
  await page.keyboard.press('Escape');

  // A small circuit in the empty top-left corner, zoomed in.
  await zoomAt(page, [55 * MM, 182 * MM], 5);
  await centerOn(page, [52 * MM, 183 * MM]);
  await viewerCanvas(page).focus();
  await page.keyboard.press('a');
  await page.getByTestId('chooser-search').fill('Device:R');
  await page.getByTestId('chooser-item-Device:R').click();
  await page.getByTestId('chooser-place').click();
  await pointAt(page, [40.64 * MM, 180.34 * MM]);
  await expect(page.getByTestId('preview-symbol')).toBeVisible();
  await shoot(page, 'schematic-place');
  await clickPoint(page, [40.64 * MM, 180.34 * MM]);
  await expect(page.getByTestId('property-designator')).toBeVisible();
  await page.keyboard.press('Escape');
  await placeSymbol(page, 'Device:C', [60.96 * MM, 180.34 * MM]);
  await settle(page);

  // Wires: from R4 pin 1 up, across and down to C3 pin 1.
  await viewerCanvas(page).focus();
  await page.keyboard.press('w');
  await clickPoint(page, [40.64 * MM, 184.15 * MM]);
  await clickPoint(page, [40.64 * MM, 189.23 * MM]);
  await pointAt(page, [60.96 * MM, 184.15 * MM]);
  await expect(page.getByTestId('preview-wire')).toBeAttached();
  await shoot(page, 'schematic-wire');
  await clickPoint(page, [60.96 * MM, 184.15 * MM]);
  await edited(page, /Draw wire/u);
  await page.keyboard.press('Escape');

  // A label on the wire, ground on both lower pins.
  await page.keyboard.press('l');
  await clickPoint(page, [50.8 * MM, 189.23 * MM]);
  await page.getByTestId('editor-prompt-input').fill('LED_CTRL');
  await shoot(page, 'schematic-label');
  await page.getByTestId('editor-prompt-input').press('Enter');
  await edited(page, /Add label/u);
  await viewerCanvas(page).focus();
  await page.keyboard.press('p');
  await clickPoint(page, [40.64 * MM, 176.53 * MM]);
  await answer(page, 'GND');
  await edited(page, /Add power port/u);
  await viewerCanvas(page).focus();
  await clickPoint(page, [60.96 * MM, 176.53 * MM]);
  await answer(page, 'GND');
  await expect(page.getByTestId('toolbar-undo')).toBeEnabled();
  await settle(page);
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');

  // The properties of the capacitor (a click on its upper pin selects it).
  await clickPoint(page, [60.96 * MM, 182.88 * MM]);
  await expect(page.getByTestId('property-designator')).toBeVisible();
  await page.getByTestId('property-value').fill('100n');
  await page.getByTestId('property-value').press('Enter');
  await expect(page.getByTestId('property-value')).toHaveValue('100n');
  await page.mouse.move(700, 840);
  await shoot(page.getByTestId('inspector'), 'schematic-properties');

  // Dragging the capacitor: the wire stretches.
  const [cx, cy] = await pointAt(page, [60.96 * MM, 182.88 * MM]);
  await page.mouse.down();
  await page.mouse.move(cx + 40, cy, { steps: 4 });
  await page.mouse.move(cx + 80, cy + 20, { steps: 4 });
  await page.waitForTimeout(300);
  await shoot(page, 'schematic-drag');
  await page.mouse.up();
  await settle(page);

  // Net highlighting.
  await page.getByTestId('tool-highlight').click();
  await clickPoint(page, [45.72 * MM, 189.23 * MM]);
  await expect(page.getByTestId('net-chip')).toBeVisible();
  await page.mouse.move(700, 840);
  await shoot(page, 'schematic-net');
  await page.getByTestId('net-chip').click();
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');

  // The electrical rules check and its settings.
  await page.getByTestId('viewer-fit').click();
  await page.getByTestId('action-erc').click();
  await expect(page.getByTestId('erc-list')).toBeVisible();
  await page.mouse.move(700, 840);
  await settle(page);
  await shoot(page, 'schematic-erc');
  await shoot(page.getByTestId('erc-panel'), 'schematic-erc-panel');
  await page.getByTestId('erc-settings').click();
  await expect(page.getByTestId('erc-matrix')).toBeVisible();
  await shoot(page.getByTestId('erc-settings-dialog'), 'schematic-erc-settings');
  await shoot(page.getByTestId('erc-matrix'), 'schematic-erc-matrix');
  await page.keyboard.press('Escape');
  await page.getByTestId('erc-close').click();

  // Find, annotate, export, grid.
  await page.getByTestId('action-find').click();
  await page.getByTestId('find-query').fill('GND');
  await expect(page.getByTestId('find-count')).toContainText('Matches');
  await shoot(page.getByTestId('find-panel'), 'schematic-find');
  await page.getByTestId('find-close').click();
  await page.getByTestId('action-annotate').click();
  await shoot(page.getByTestId('annotate-dialog'), 'schematic-annotate');
  await page.keyboard.press('Escape');
  await page.getByTestId('action-export').click();
  await shoot(page.getByTestId('export-menu'), 'schematic-export');
  await page.getByTestId('action-export').click();
  await page.getByTestId('action-grid').click();
  await expect(page.getByTestId('grid-status')).toBeVisible();
  await shoot(page.getByTestId('grid-assistant'), 'schematic-grid');
  await page.getByTestId('action-grid').click();
  await close();

  // The guide on the empty sheet of a new project, and the dark theme.
  const dark = await start({ settings: { theme: 'dark' } });
  await dark.page.setViewportSize({ width: 1400, height: 860 });
  await createDemo(dark.page, 'First Schematic', 'empty');
  await openDocument(dark.page, 'Root');
  await expect(dark.page.getByTestId('guide')).toBeVisible();
  await dark.page.mouse.move(900, 840);
  await shoot(dark.page, 'schematic-guide-dark');
  await shoot(dark.page.getByTestId('guide'), 'schematic-guide');
  await dark.close();
});

test('net navigator', async () => {
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await page.locator('[data-testid^="tree-doc:"]').filter({ hasText: 'Top sheet' }).dblclick();
  await settle(page);
  await page.getByTestId('action-find').click();
  await page.getByTestId('find-query').fill('GND');
  await page.getByTestId('find-hits').getByRole('button').first().click();
  await page.getByTestId('find-query').press('Escape');
  await settle(page);
  const canvas = viewerCanvas(page);
  const box = await canvas.boundingBox();
  await canvas.dblclick({
    position: { x: (box?.width ?? 0) / 2, y: (box?.height ?? 0) / 2 },
    modifiers: ['ControlOrMeta'],
  });
  await expect(page.getByTestId('net-navigator')).toContainText('Net GND');
  await settle(page);
  await page.mouse.move(700, 840);
  await shoot(page, 'schematic-net-navigator');
  await shoot(page.getByTestId('net-navigator'), 'schematic-net-navigator-panel');
  await close();
});

/** The drawn canvas of the symbol or footprint editor. */
function itemCanvas(page: Page): Locator {
  return page.locator('[data-testid="item-canvas-area"][data-ready="true"]');
}

/** Waits until the item view stops moving. */
async function settleItem(page: Page): Promise<void> {
  const canvas = itemCanvas(page);
  await canvas.waitFor();
  await expect(async () => {
    const first = await canvas.getAttribute('data-view');
    await page.waitForTimeout(150);
    expect(await canvas.getAttribute('data-view')).toBe(first);
  }).toPass();
}

async function clickItem(page: Page, at: Point): Promise<void> {
  const [x, y] = await toScreen(itemCanvas(page), at);
  await page.mouse.move(x, y);
  await page.mouse.click(x, y);
}

/** Types into a table cell and saves it. */
async function cell(page: Page, testId: string, value: string): Promise<void> {
  await page.getByTestId(testId).fill(value);
  await page.getByTestId(testId).press('Enter');
  await expect(page.getByTestId(testId)).toHaveValue(value);
}

test('library editor', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const { page, close } = await start({
    settings: { theme: 'light' },
    libraryFeed: demoLibraryRelease(),
  });
  await page.setViewportSize({ width: 1600, height: 940 });
  // The demo base library, for the library picker.
  await page.getByTestId('library').click();
  await page.getByTestId('library-download').click();
  await expect(page.getByTestId('library-manager')).toHaveAttribute('data-installed', 'true');
  await page.getByTestId('library-close').click();
  await createDemo(page, 'Level Shifter', 'board-2l');
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Project library' }).dblclick();
  await expect(page.getByTestId('library-editor')).toBeVisible();
  await page.getByTestId('libedit-item-Q_NPN_BCE').click();
  await settleItem(page);
  await shoot(page, 'libedit-library');

  // A box symbol from the pin table of a datasheet.
  await page.getByTestId('libedit-new').click();
  await page.getByTestId('libedit-start-box').click();
  await page.getByTestId('libedit-name-input').fill('TXS0102');
  await page
    .getByTestId('libedit-start-pins')
    .fill('1\tB2\tB\n2\tGND\tW\n3\tVCCA\tW\n4\tA2\tB\n5\tA1\tB\n6\tOE\tI\n7\tVCCB\tW\n8\tB1\tB');
  await shoot(page.getByTestId('libedit-name-dialog'), 'libedit-new-box');
  await page.getByTestId('libedit-name-confirm').click();
  await expect(page.getByTestId('item-name')).toHaveText('TXS0102');
  await settleItem(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'libedit-new-box-result');

  // A new symbol: four pins from a pasted list on the left …
  await page.getByTestId('libedit-new').click();
  await page.getByTestId('libedit-name-input').fill('LVL_SHIFT_2CH');
  await shoot(page.getByTestId('libedit-name-dialog'), 'libedit-new');
  await page.getByTestId('libedit-name-confirm').click();
  await expect(page.getByTestId('item-name')).toHaveText('LVL_SHIFT_2CH');
  await settleItem(page);
  await page.getByTestId('paste-pins').click();
  await page.getByTestId('paste-pins-text').fill('1\tVCCA\tW\n2\tA1\tB\n3\tA2\tB\n4\tGND\tW');
  await shoot(page.getByTestId('paste-pins-dialog'), 'libedit-paste-pins');
  await page.getByTestId('paste-pins-add').click();
  await expect(page.getByTestId('pin-row-3')).toBeVisible();

  // … four pins with the pin tool on the right (R turns them to the left) …
  await page.getByTestId('item-tool-pin').click();
  await itemCanvas(page).focus();
  await page.keyboard.press('r');
  await page.keyboard.press('r');
  await expect(page.getByTestId('pin-default-direction')).toHaveValue('left');
  for (const [index, y] of [0, -2.54, -5.08, -7.62].entries()) {
    await clickItem(page, [7.62 * MM, y * MM]);
    await expect(page.getByTestId(`pin-row-${String(index + 4)}`)).toBeVisible();
  }
  await shoot(page.getByTestId('item-options'), 'libedit-pin-options');
  // … and the body.
  await page.getByTestId('item-tool-rect').click();
  await clickItem(page, [-5.08 * MM, 2.54 * MM]);
  await clickItem(page, [5.08 * MM, -10.16 * MM]);
  await expect(page.getByTestId('selection-props')).toContainText('Graphic');
  await page.keyboard.press('Escape');
  for (const [row, name] of [
    [4, 'B1'],
    [5, 'B2'],
    [6, 'OE'],
    [7, 'VCCB'],
  ] as const) {
    await cell(page, `pin-name-${String(row)}`, name);
  }
  await page.getByTestId('pin-kind-4').selectOption('bidirectional');
  await page.getByTestId('pin-kind-5').selectOption('bidirectional');
  await page.getByTestId('pin-kind-6').selectOption('input');
  await page.getByTestId('pin-kind-7').selectOption('powerIn');
  await page.getByTestId('prop-description').fill('Two-channel bidirectional level shifter');
  await page.getByTestId('prop-description').blur();
  await page.getByRole('button', { name: 'Fit to window' }).first().click();
  await settleItem(page);
  // Rows 2 and 3 selected for a bulk edit.
  await page.getByTestId('pin-row-1').click({ position: { x: 4, y: 4 } });
  await page.getByTestId('pin-row-2').click({ position: { x: 4, y: 4 }, modifiers: ['Shift'] });
  await expect(page.getByTestId('pin-table')).toContainText('2 selected');
  await page.mouse.move(10, 10);
  await page
    .getByTestId('pin-table')
    .locator('.item-table__scroll')
    .evaluate((element) => {
      element.scrollTop = 0;
    });
  await shoot(page, 'libedit-symbol');
  await shoot(page.getByTestId('pin-table'), 'libedit-pin-table');

  // One pin selected: its properties.
  await page.getByTestId('pin-row-6').click({ position: { x: 4, y: 4 } });
  await expect(page.getByTestId('selection-props')).toContainText('Pin 7');
  await shoot(page.getByTestId('selection-props'), 'libedit-pin-properties');

  // A De Morgan body and a second unit.
  await page.getByTestId('body-alternate').click();
  await expect(page.getByTestId('body-alternate')).toHaveText('De Morgan');
  await page.getByTestId('body-alternate').click();
  await settleItem(page);
  await shoot(page.getByTestId('unit-bar'), 'libedit-units');
  await page.getByTestId('body-normal').click();
  await settleItem(page);

  // The footprint wizard.
  await page.getByTestId('libedit-kind-footprint').click();
  await page.getByTestId('libedit-wizard').click();
  await page.getByTestId('fpwizard-preset').selectOption('QFN-32 5x5');
  await expect(page.getByTestId('fpwizard-preview')).toContainText('33 pads');
  await shoot(page.getByTestId('fpwizard-dialog'), 'libedit-wizard-qfn');
  await page.getByTestId('fpwizard-preset').selectOption('SOIC-8');
  await page.getByTestId('fpwizard-density').selectOption('most');
  await expect(page.getByTestId('fpwizard-name')).toHaveValue('SOIC-8_3.9x4.9mm_P1.27mm');
  await page.getByTestId('fpwizard-name').fill('SOIC-8_HandSolder');
  await shoot(page.getByTestId('fpwizard-dialog'), 'libedit-wizard');
  await page.getByTestId('fpwizard-create').click();
  await expect(page.getByTestId('item-name')).toHaveText('SOIC-8_HandSolder');
  await settleItem(page);
  // A 3D model reference and pad 1 selected.
  await page
    .getByTestId('model-add-path')
    .fill('${KICAD9_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8_3.9x4.9mm_P1.27mm.step');
  await page.getByTestId('model-add').click();
  await expect(page.getByTestId('model-0')).toBeVisible();
  await page.getByTestId('pad-row-0').click({ position: { x: 4, y: 4 } });
  await expect(page.getByTestId('selection-props')).toContainText('Pad 1');
  await page.mouse.move(10, 10);
  await shoot(page, 'libedit-footprint');
  await shoot(page.getByTestId('pad-table'), 'libedit-pad-table');
  await shoot(page.getByTestId('selection-props'), 'libedit-pad-properties');
  await shoot(page.getByTestId('item-models'), 'libedit-models');

  // A pad array.
  await page.getByTestId('pad-array').click();
  await page.getByTestId('pad-array-columns').fill('2');
  await page.getByTestId('pad-array-rows').fill('3');
  await page.getByTestId('pad-array-rows').press('Tab');
  await expect(page.getByTestId('pad-array-add')).toHaveText('Add 6 pads');
  await shoot(page.getByTestId('pad-array-dialog'), 'libedit-pad-array');
  await page.keyboard.press('Escape');

  // The checks of the whole library.
  await page.getByTestId('tab-checks').click();
  await page.getByTestId('check-library').click();
  await expect(page.getByTestId('library-findings')).toBeVisible();
  await page
    .getByTestId('library-findings')
    .locator('summary')
    .first()
    .click({ position: { x: 4, y: 6 } });
  await shoot(page.getByTestId('checks-panel'), 'libedit-checks');
  await page.getByTestId('tab-table').click();

  // A component: symbol, footprint and order data.
  await page.getByTestId('libedit-kind-component').click();
  await page.getByTestId('libedit-new').click();
  await page.getByTestId('libedit-name-input').fill('LVL_SHIFT_2CH_SO8');
  await page.getByTestId('libedit-name-confirm').click();
  await page.getByTestId('component-symbol').selectOption('LVL_SHIFT_2CH');
  // The library picker (a footprint of the base library); here the
  // footprint drawn above is used instead.
  await page.getByTestId('component-footprint-library').click();
  await page.getByTestId('picker-search').fill('SOIC');
  await page.locator('[data-testid^="picker-item-"][data-name="SOIC-8"]').first().click();
  await expect(page.getByTestId('picker-preview')).toHaveAttribute('data-state', 'ready');
  await page.waitForTimeout(300);
  await shoot(page.getByTestId('library-picker'), 'libedit-picker');
  await page.getByTestId('library-picker').getByRole('button', { name: 'Cancel' }).click();
  await page.getByTestId('component-footprint').fill('SOIC-8_HandSolder');
  await page.getByTestId('component-footprint').press('Enter');
  await cell(page, 'component-value', 'LVL_SHIFT_2CH');
  await cell(page, 'component-manufacturer', 'Example Semiconductors');
  await cell(page, 'component-mpn', 'EX-LS2-SO8');
  await page.getByTestId('prop-description').fill('Two-channel level shifter, SOIC-8');
  await page.getByTestId('prop-description').blur();
  await page.getByTestId('supplier-new').fill('Example Distribution');
  await page.getByTestId('supplier-add').click();
  await cell(page, 'supplier-pn-0', '123-EXLS2SO8');
  await expect(page.getByTestId('component-pin-map')).toContainText('VCCB');
  await page.mouse.move(10, 10);
  await shoot(page, 'libedit-component');

  // Placing the component on the sheet.
  await openDocument(page, 'Root');
  await viewerCanvas(page).focus();
  await page.keyboard.press('a');
  await page.getByTestId('chooser-search').fill('shift');
  await page.getByTestId('chooser-component-LVL_SHIFT_2CH_SO8').click();
  await expect(page.getByTestId('symbol-preview')).toBeVisible();
  await shoot(page.getByTestId('symbol-chooser'), 'libedit-chooser-component');
  await page.keyboard.press('Escape');
  await page.getByTestId('toolbar-save').click();
  await expect(page.getByTestId('dirty-indicator')).toHaveAttribute('data-dirty', 'false');
  await close();

  // The dark theme.
  const dark = await start({ settings: { theme: 'dark' } });
  await dark.page.setViewportSize({ width: 1600, height: 940 });
  await queueDialogAnswer(dark.app, join(PROJECTS, 'Level Shifter', 'Level Shifter.ewproj'));
  await dark.page.getByTestId('open-project').click();
  await dark.page.locator('[data-testid^="tree-doc:"]', { hasText: 'Project library' }).dblclick();
  await dark.page.getByTestId('libedit-kind-footprint').click();
  await settleItem(dark.page);
  await dark.page.mouse.move(10, 10);
  await shoot(dark.page, 'libedit-footprint-dark');
  await dark.close();
});

interface BoardJson {
  footprints: {
    id: string;
    designator: string;
    at: Point;
    rotation?: number;
    side?: string;
    pads: { number: string; at: Point; net?: string }[];
  }[];
}

function readBoardJson(project: string): BoardJson {
  const dir = join(PROJECTS, project, 'pcb');
  const file = readdirSync(dir).find((name) => !name.startsWith('.'));
  return JSON.parse(readFileSync(join(dir, file ?? ''), 'utf8')) as BoardJson;
}

test('layout editor', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const board = readBoardJson('Blinky');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // The editor with the online design rules check and the ratsnest.
  await page.getByTestId('board-fill').click();
  await edited(page, /fill-zones|Fill/u);
  await page.getByTestId('board-drc').click();
  await expect(page.getByTestId('drc-summary')).toBeVisible();
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'layout-editor');
  await shoot(page.getByTestId('drc-panel'), 'layout-drc-panel');
  await shoot(page.getByTestId('board-tool-palette'), 'layout-tools');

  // A footprint in the inspector.
  const u1 = board.footprints.find((f) => f.designator === 'U1');
  if (u1 !== undefined) {
    await clickPoint(page, u1.at);
    await expect(page.getByTestId('board-properties')).toBeVisible();
    await page.mouse.move(10, 10);
    await shoot(page.getByTestId('inspector'), 'layout-properties');
    await page.keyboard.press('Escape');
  }

  // Routing: from a pad of a net towards a free spot.
  const fp = board.footprints.find(
    (f) => f.designator === 'R3' || (f.pads.some((p) => p.net !== undefined) && !f.rotation),
  );
  const pad = fp?.pads.find((p) => p.net !== undefined);
  if (fp !== undefined && pad !== undefined) {
    const start: Point = [fp.at[0] + pad.at[0], fp.at[1] + pad.at[1]];
    await viewerCanvas(page).focus();
    await page.keyboard.press('x');
    await clickPoint(page, start);
    await expect(page.getByTestId('route-status')).toBeVisible();
    const [sx, sy] = await toScreen(viewerCanvas(page), start);
    await page.mouse.move(sx + 40, sy + 90, { steps: 8 });
    await expect(page.getByTestId('route-preview')).toBeVisible();
    await settle(page);
    await shoot(page, 'layout-routing');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
  }

  // Dialogs.
  await page.getByTestId('board-rules').click();
  const rules = page.getByTestId('rules-dialog');
  await expect(page.getByTestId('class-name-0')).toHaveValue('Default');
  await shoot(rules, 'layout-rules-classes');
  await page.getByTestId('rules-tab-constraints').click();
  await shoot(rules, 'layout-rules-minimums');
  // A board maker chosen (not applied: the board keeps its values).
  await page.getByTestId('rules-maker-select').selectOption('jlcpcb');
  await shoot(page.getByTestId('rules-maker'), 'layout-rules-maker');
  await page.getByTestId('rules-maker-select').selectOption('');
  await page.getByTestId('rules-tab-custom').click();
  // Rules imported with the project come first.
  const first = await rules.locator('[data-testid^="rule-name-"]').count();
  const [hv, broken] = [String(first), String(first + 1)];
  await page.getByTestId('rule-add').click();
  await page.getByTestId(`rule-name-${hv}`).fill('HV spacing');
  await page.getByTestId(`rule-name-${hv}`).press('Enter');
  await page
    .getByTestId(`rule-condition-${hv}`)
    .fill("A.netclass == 'Power' && B.netclass != 'Power'");
  await page.getByTestId(`rule-condition-${hv}`).press('Enter');
  await page.getByTestId(`rule-clearance-${hv}`).check();
  await page.getByTestId(`rule-value-clearance-${hv}`).fill('0.5');
  await page.getByTestId(`rule-value-clearance-${hv}`).press('Enter');
  await page.getByTestId('rule-add').click();
  await page.getByTestId(`rule-condition-${broken}`).fill("A.type == 'via' && A.layer = 'cu.top'");
  await page.getByTestId(`rule-condition-${broken}`).press('Enter');
  await expect(page.getByTestId(`rule-error-${broken}`)).toBeVisible();
  await shoot(rules, 'layout-rules-custom');
  await page.getByTestId('rules-tab-checks').click();
  await shoot(rules, 'layout-rules-checks');
  await rules.getByRole('button', { name: 'Cancel' }).click();

  await boardTool(page, 'board-setup');
  const setup = page.getByTestId('setup-dialog');
  await expect(page.getByTestId('preset-standard-2l')).toBeVisible();
  await shoot(setup, 'layout-setup-presets');
  await page.getByTestId('setup-tab-stackup').click();
  await expect(page.getByTestId('stackup-table')).toBeVisible();
  await shoot(setup, 'layout-setup-stackup');
  await page.getByTestId('setup-tab-outline').click();
  await shoot(setup, 'layout-setup-outline');
  await setup.getByRole('button', { name: 'Cancel' }).click();

  await page.getByTestId('board-update').click();
  const sync = page.getByTestId('sync-dialog');
  await expect(page.getByTestId('sync-none').or(page.getByTestId('sync-list'))).toBeVisible();
  await shoot(sync, 'layout-sync');
  await sync.getByRole('button', { name: 'Cancel' }).click();

  // A new zone: its settings dialog.
  await viewerCanvas(page).focus();
  await page.keyboard.press('z');
  const box = await viewerCanvas(page).boundingBox();
  if (box !== null) {
    for (const [fx, fy] of [
      [0.62, 0.25],
      [0.8, 0.25],
      [0.8, 0.45],
      [0.62, 0.45],
    ] as const) {
      await page.mouse.click(box.x + box.width * fx, box.y + box.height * fy);
    }
    await settle(page);
    await shoot(page.locator('.viewer__area'), 'layout-zone-drawing');
    await page.keyboard.press('Enter');
    const zone = page.getByTestId('zone-dialog');
    await expect(zone).toBeVisible();
    await page.getByTestId('zone-name').fill('Shield');
    await page.getByTestId('zone-name').press('Enter');
    await page.getByTestId('zone-net').selectOption({ label: 'GND' });
    await shoot(zone, 'layout-zone-dialog');
    await page.getByTestId('zone-save').click();
    await expect(zone).toBeHidden();
    await edited(page, /fill-zones|Fill/u);
    await page.mouse.move(10, 10);
    await shoot(page, 'layout-zone-filled');
  }

  // The DXF import.
  const dxf = '/tmp/ElectronicWerk/Drawings/enclosure.dxf';
  mkdirSync('/tmp/ElectronicWerk/Drawings', { recursive: true });
  writeFileSync(
    dxf,
    [
      ...['0', 'SECTION', '2', 'HEADER', '9', '$INSUNITS', '70', '4', '0', 'ENDSEC'],
      ...['0', 'SECTION', '2', 'ENTITIES'],
      ...['0', 'LWPOLYLINE', '8', 'BOARD', '90', '6', '70', '1'],
      ...['10', '0', '20', '0', '10', '60', '20', '0', '42', '0'],
      ...['10', '60', '20', '35', '42', '0.4142', '10', '50', '20', '45'],
      ...['10', '0', '20', '45', '10', '0', '20', '0'],
      ...['0', 'CIRCLE', '8', 'HOLES', '10', '5', '20', '5', '40', '1.6'],
      ...['0', 'CIRCLE', '8', 'HOLES', '10', '55', '20', '5', '40', '1.6'],
      ...['0', 'TEXT', '8', 'NOTES', '1', 'Enclosure rev 2'],
      ...['0', 'ENDSEC', '0', 'EOF', ''],
    ].join('\n'),
  );
  await queueDialogAnswer(app, dxf);
  await boardTool(page, 'board-dxf');
  await page.getByTestId('dxf-choose').click();
  await expect(page.getByTestId('dxf-summary')).toBeVisible();
  await shoot(page.getByTestId('dxf-dialog'), 'layout-dxf');
  await page.getByTestId('dxf-dialog').getByRole('button', { name: 'Cancel' }).click();
  await close();
});

// --- Blind, buried and microvias (M15) ---------------------------------------

/**
 * Waits until the live route has settled near a screen point: the router
 * answered for the last mouse position (the grid snap may move the end a
 * little).
 */
async function previewReaches(page: Page, x: number, y: number): Promise<void> {
  const preview = page.getByTestId('route-preview');
  const box = await viewerCanvas(page).boundingBox();
  let last = '';
  await expect
    .poll(
      async () => {
        const text = ((await preview.getAttribute('points')) ?? '').trim();
        const stable = text === last;
        last = text;
        const [px, py] = (text.split(/\s+/u).at(-1) ?? '').split(',').map(Number);
        const near = Math.hypot((px ?? 0) + (box?.x ?? 0) - x, (py ?? 0) + (box?.y ?? 0) - y) < 60;
        return stable && near && (await preview.getAttribute('data-reached')) === 'true';
      },
      { intervals: [250] },
    )
    .toBe(true);
}

/** A made-up logo: a ring, a bolt and a word. */
const LOGO_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="480" height="160" viewBox="0 0 480 160">' +
  '<rect width="480" height="160" fill="white"/>' +
  '<circle cx="80" cy="80" r="62" fill="none" stroke="black" stroke-width="18"/>' +
  '<path d="M92 30 L58 88 H80 L68 132 L104 70 H82 Z" fill="black"/>' +
  '<text x="160" y="104" font-family="Helvetica, Arial, sans-serif" font-size="64" ' +
  'font-weight="700" fill="black">VOLTA</text></svg>';

test('everyday editing', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const board = readBoardJson('Blinky') as BoardJson & {
    tracks: { layer: string; start: Point; end: Point }[];
  };
  const part = (name: string): Point =>
    board.footprints.find((f) => f.designator === name)?.at ?? [0, 0];
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  const canvas = viewerCanvas(page);
  const box = await canvas.boundingBox();
  const empty = async (): Promise<void> => {
    await page.mouse.click((box?.x ?? 0) + (box?.width ?? 0) - 14, (box?.y ?? 0) + 14);
  };

  // The selection filter: tracks and vias cannot be picked.
  await page.getByTestId('selection-filter-toggle').click();
  await page.getByTestId('selection-filter-tracks').click();
  await page.getByTestId('selection-filter-vias').click();
  await shoot(page.getByTestId('selection-filter'), 'selection-filter');
  await page.getByTestId('selection-filter-all').click();
  await page.getByTestId('selection-filter-toggle').click();

  // Select similar: the longest top track, then all of its width.
  const length = (t: { start: Point; end: Point }): number =>
    Math.hypot(t.end[0] - t.start[0], t.end[1] - t.start[1]);
  const track = board.tracks
    .filter((t) => t.layer === 'cu.top')
    .sort((x, y) => length(y) - length(x))[0];
  if (track !== undefined) {
    await clickPoint(page, [
      (track.start[0] + track.end[0]) / 2,
      (track.start[1] + track.end[1]) / 2,
    ]);
    await expect(page.getByTestId('inspector-title')).toContainText('Track');
    await page.getByTestId('select-similar').click();
    await page.mouse.move(10, 10);
    await shoot(page.getByTestId('inspector'), 'select-similar');
    await page.getByTestId('similar-select').click();
    await expect(page.getByTestId('inspector-title')).toContainText('objects selected');
    await settle(page);
    await page.mouse.move(10, 10);
    await shoot(page, 'multi-edit');
    await shoot(page.getByTestId('inspector'), 'multi-edit-panel');
    await empty();
  }

  // Net inspector: sorted by length, VCC and /OUT coloured.
  await page.getByTestId('board-nets').click();
  await page.getByTestId('net-sort-length').click();
  const row = (name: string): Locator =>
    page.locator(`[data-testid="net-row"][data-name="${name}"]`);
  await row('VCC').locator('input[type="checkbox"]').check();
  await page.getByTestId('net-tick-color-1e88e5').click();
  await edited(page, /Change project properties/u);
  await row('VCC').locator('input[type="checkbox"]').uncheck();
  await row('/OUT').locator('input[type="checkbox"]').check();
  await page.getByTestId('net-tick-color-fb8c00').click();
  await edited(page, /Change project properties/u);
  await row('/OUT').locator('input[type="checkbox"]').uncheck();
  await row('GND').locator('input[type="checkbox"]').check();
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'net-inspector');
  await shoot(page.getByTestId('net-inspector'), 'net-inspector-panel');
  await page.getByTestId('net-inspector-close').click();

  // The colour of a net in the properties of a track.
  if (track !== undefined) {
    await clickPoint(page, [
      (track.start[0] + track.end[0]) / 2,
      (track.start[1] + track.end[1]) / 2,
    ]);
    await expect(page.getByTestId('net-color')).toBeVisible();
    await page.mouse.move(10, 10);
    await shoot(page.getByTestId('inspector'), 'net-color-picker');
    await empty();
  }

  // Groups: two resistors, grouped.
  await clickPoint(page, part('R1'));
  await page.keyboard.down('Shift');
  await clickPoint(page, part('R2'));
  await page.keyboard.up('Shift');
  await expect(page.getByTestId('board-group')).toBeVisible();
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('inspector'), 'group-actions');
  await page.getByTestId('board-group').click();
  await edited(page, /Group/u);
  await empty();
  await clickPoint(page, part('R1'));
  await expect(page.getByTestId('board-ungroup')).toBeVisible();
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'group-selected');
  await empty();

  // A logo below the timer, a QR code on the right.
  const folder = mkdtempSync(join(tmpdir(), 'ew-logo-'));
  const logo = join(folder, 'volta-logo.svg');
  writeFileSync(logo, LOGO_SVG);
  await centerOn(page, [(part('J1')[0] + part('U1')[0]) / 2 + 4_000_000, part('J1')[1]]);
  await boardTool(page, 'board-picture');
  const dialog = page.getByTestId('picture-dialog');
  await dialog.getByTestId('picture-file').setInputFiles(logo);
  await dialog.getByTestId('picture-width').fill('14');
  await expect(dialog.getByTestId('picture-preview')).toBeVisible();
  await shoot(dialog, 'picture-logo');
  await dialog.getByTestId('picture-add').click();
  await edited(page, /Add picture/u);
  await centerOn(page, [part('D1')[0] - 3_000_000, (part('D1')[1] + part('J1')[1]) / 2]);
  await boardTool(page, 'board-picture');
  await dialog.getByTestId('picture-tab-qr').click();
  await dialog.getByTestId('picture-text').fill('https://example.com/volta/rev-a');
  await dialog.getByTestId('picture-width').fill('9');
  await expect(dialog.getByTestId('picture-preview')).toBeVisible();
  await shoot(dialog, 'picture-qr');
  await dialog.getByTestId('picture-add').click();
  await edited(page, /Add QR code/u);
  await empty();
  await page.getByTestId('viewer-fit').click();
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'picture-board');

  // Net colours on the sheet too.
  await page.locator('[data-testid^="tree-doc:"]').filter({ hasText: 'Top sheet' }).dblclick();
  await settle(page);
  const sheetDir = join(PROJECTS, 'Blinky', 'schematics');
  const sheetFile = readdirSync(sheetDir).find((name) => name.endsWith('.ewsch')) ?? '';
  const sheet = JSON.parse(readFileSync(join(sheetDir, sheetFile), 'utf8')) as {
    symbols: { designator: string; at: Point }[];
  };
  const timer = sheet.symbols.find((entry) => entry.designator === 'U1')?.at ?? [0, 0];
  await page.getByTestId('viewer-fit').click();
  await settle(page);
  await zoomAt(page, timer, 4);
  await empty();
  await page.mouse.move(10, 10);
  await shoot(page, 'net-colors-sheet');

  // Keyboard shortcuts: one key changed.
  await page.getByTestId('open-settings').click();
  await page.getByTestId('shortcut-settings').locator('summary').click();
  const key = page.getByTestId('shortcut-key-board.route');
  await key.click();
  await page.keyboard.press('w');
  await expect(key).toHaveText('W');
  await page.getByTestId('shortcut-key-board.pair').click();
  await page.keyboard.press('v');
  await expect(page.getByTestId('shortcut-message')).toBeVisible();
  await page.getByTestId('shortcut-board.select').scrollIntoViewIfNeeded();
  await shoot(page.getByTestId('settings-dialog'), 'shortcut-settings');
  await page.getByTestId('shortcuts-reset-all').click();
  await page.keyboard.press('Escape');

  // The calculators.
  await page.getByTestId('toolbar-calculators').click();
  const calculators = page.getByTestId('calculators');
  await expect(calculators.getByTestId('calc-pair').first()).toBeVisible();
  await shoot(calculators, 'calculator-divider');
  await calculators.getByTestId('calc-tab-regulator').click();
  await calculators.getByTestId('calc-iadj').fill('50u');
  await expect(calculators.getByTestId('calc-pair').first()).toBeVisible();
  await shoot(calculators, 'calculator-regulator');
  await calculators.getByTestId('calc-tab-series').click();
  await expect(calculators.getByTestId('calc-pair')).toHaveCount(7);
  await shoot(calculators, 'calculator-series');
  await calculators.getByTestId('calc-tab-track').click();
  await calculators.getByTestId('calc-current-in').fill('2');
  await expect(calculators.getByTestId('calc-width')).toBeVisible();
  await shoot(calculators, 'calculator-track');
  await calculators.getByTestId('calc-tab-via').click();
  await expect(calculators.getByTestId('calc-current')).toBeVisible();
  await shoot(calculators, 'calculator-via');
  await calculators.getByTestId('calc-tab-fusing').click();
  await expect(calculators.getByTestId('calc-current')).toBeVisible();
  await shoot(calculators, 'calculator-fusing');
  await calculators.getByTestId('calc-tab-divider').click();
  await page.keyboard.press('Escape');
  await close();
});

/** The box of every point in a board's outline shapes: [minX, minY, maxX, maxY]. */
function outlineBox(board: { shapes?: { layer: string; geometry: unknown }[] }): number[] {
  const xs: number[] = [];
  const ys: number[] = [];
  const walk = (value: unknown): void => {
    if (Array.isArray(value)) {
      if (value.length === 2 && value.every((v) => typeof v === 'number')) {
        const [x, y] = value as [number, number];
        xs.push(x);
        ys.push(y);
      } else {
        value.forEach(walk);
      }
    } else if (value !== null && typeof value === 'object') {
      Object.values(value).forEach(walk);
    }
  };
  for (const shape of board.shapes ?? []) {
    if (shape.layer === 'outline') {
      walk(shape.geometry);
    }
  }
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

async function importBlinky(app: LaunchedApp['app'], page: Page): Promise<void> {
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
}

test('layout construction', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await importBlinky(app, page);
  const board = readBoardJson('Blinky') as BoardJson & {
    shapes: { layer: string; geometry: unknown }[];
    vias: { at: Point }[];
  };
  const part = (name: string): Point =>
    board.footprints.find((f) => f.designator === name)?.at ?? [0, 0];
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  const [x0, y0, , y1] = outlineBox(board) as [number, number, number, number];

  // Dimensions (the board's width comes with Blinky): its height left of
  // it, the distance of R1 and D1 above it, and a leader.
  const canvas = viewerCanvas(page);
  const dimension = async (kind: string, a: Point, b: Point, line: Point): Promise<void> => {
    await page.getByTestId('board-dimension-kind').selectOption(kind);
    await clickPoint(page, a);
    await clickPoint(page, b);
    const [px, py] = await pointAt(page, line);
    await page.mouse.move(px, py, { steps: 4 });
    await expect(page.getByTestId('dimension-preview')).toBeVisible();
    await page.mouse.click(px, py);
    await edited(page, /Add dimension/u);
  };
  // Room around the board for the dimension lines.
  const view = await canvas.boundingBox();
  await page.mouse.move(
    (view?.x ?? 0) + (view?.width ?? 0) / 2,
    (view?.y ?? 0) + (view?.height ?? 0) / 2,
  );
  await page.mouse.wheel(0, 400);
  await settle(page);
  await page.getByTestId('board-tool-dimension').click();
  await dimension('vertical', [x0, y0], [x0, y1], [x0 - 4 * MM, y1]);
  await dimension('horizontal', part('R1'), part('D1'), [part('D1')[0], y1 + 4 * MM]);
  await page.getByTestId('board-dimension-kind').selectOption('leader');
  await clickPoint(page, part('U1'));
  await clickPoint(page, [part('U1')[0] - 2 * MM, part('U1')[1] - 9 * MM]);
  await page.getByTestId('board-prompt-input').fill('Timer IC');
  await page.getByTestId('board-prompt-input').press('Enter');
  await edited(page, /Add dimension/u);
  await canvas.focus();
  await page.keyboard.press('Escape');
  await page.getByTestId('viewer-fit').click();
  await settle(page);
  await page.mouse.move(
    (view?.x ?? 0) + (view?.width ?? 0) / 2,
    (view?.y ?? 0) + (view?.height ?? 0) / 2,
  );
  await page.mouse.wheel(0, 160);
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'dimensions');
  await clickPoint(page, [x0 - 4 * MM, (y0 + y1) / 2]);
  await expect(page.getByTestId('inspector-title')).toContainText('30.00 mm');
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('inspector'), 'dimension-properties');
  await page.keyboard.press('Escape');

  // A room for the output stage; U1 goes in.
  const c2 = part('C2');
  const d1 = part('D1');
  await page.getByTestId('board-tool-room').click();
  await clickPoint(page, [c2[0] - 3 * MM, c2[1] - 3 * MM]);
  await clickPoint(page, [d1[0] + 3 * MM, part('R3')[1] - 3 * MM]);
  await page.getByTestId('board-prompt-input').fill('Output');
  await page.getByTestId('board-prompt-input').press('Enter');
  await edited(page, /Add room/u);
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('inspector'), 'room-properties');
  // Beside the leader, which starts in the middle of U1.
  await page.keyboard.down('Shift');
  await clickPoint(page, [part('U1')[0] + 1 * MM, part('U1')[1] + 1.5 * MM]);
  await page.keyboard.up('Shift');
  await page.getByTestId('room-place').click();
  await edited(page, /Place in room/u);
  await page.mouse.move(10, 10);
  await shoot(page, 'rooms');
  await page.keyboard.press('Escape');

  // Creepage: 8 mm between VCC and GND.
  await page.getByTestId('board-rules').click();
  const rules = page.getByTestId('rules-dialog');
  await page.getByTestId('rules-tab-custom').click();
  const mains = String(await rules.locator('[data-testid^="rule-name-"]').count());
  await page.getByTestId('rule-add').click();
  await page.getByTestId(`rule-name-${mains}`).fill('Mains creepage');
  await page.getByTestId(`rule-name-${mains}`).press('Enter');
  await page.getByTestId(`rule-condition-${mains}`).fill("A.net == 'VCC' && B.net == 'GND'");
  await page.getByTestId(`rule-condition-${mains}`).press('Enter');
  await page.getByTestId(`rule-creepage-${mains}`).check();
  await page.getByTestId(`rule-value-creepage-${mains}`).fill('8');
  await page.getByTestId(`rule-value-creepage-${mains}`).press('Enter');
  await page.mouse.move(10, 10);
  await shoot(rules, 'creepage-rule');
  await page.getByTestId('rules-save').click();
  await expect(rules).toBeHidden();
  await page.getByTestId('board-drc').click();
  await expect(page.getByTestId('drc-finding-creepage').first()).toBeVisible();
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('drc-panel'), 'creepage-findings');

  // A via filled and capped (IPC-4761 type VII).
  const via = board.vias[0];
  if (via !== undefined) {
    await viewerCanvas(page).focus();
    await page.keyboard.press('Escape');
    await clickPoint(page, via.at);
    await expect(page.getByTestId('board-prop-via-fill')).toBeVisible();
    await page.getByTestId('board-prop-via-fill').selectOption('filledCapped');
    await expect(page.getByTestId('board-prop-via-fill')).toHaveValue('filledCapped');
    await settle(page);
    await page.mouse.move(10, 10);
    await shoot(page.getByTestId('inspector'), 'via-fill');
  }
  await close();
});

test('padstacks', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const { page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1600, height: 940 });
  await createDemo(page, 'Level Shifter', 'board-2l');
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Project library' }).dblclick();
  await expect(page.getByTestId('library-editor')).toBeVisible();
  await page.getByTestId('libedit-kind-footprint').click();
  await page.getByTestId('libedit-wizard').click();
  await page.getByTestId('fpwizard-preset').selectOption('DIP-8');
  await page.getByTestId('fpwizard-create').click();
  await expect(page.getByTestId('fpwizard-dialog')).toBeHidden();
  await settleItem(page);
  const row = page.getByTestId('pad-row-0').locator('td').first();
  const rowBox = await row.boundingBox();
  await row.click({ position: { x: 1, y: (rowBox?.height ?? 20) / 2 } });
  await expect(page.getByTestId('sel-pad-stack')).toBeVisible();
  await page.getByTestId('sel-pad-stack-inner').click();
  await expect(page.getByTestId('sel-pad-stack-inner')).toBeChecked();
  await page.getByTestId('sel-pad-stack-inner-shape').selectOption('circle');
  await page.getByTestId('sel-pad-stack-back').click();
  await expect(page.getByTestId('sel-pad-stack-back')).toBeChecked();
  await page.getByTestId('sel-pad-stack-back-shape').selectOption('roundRect');
  await expect(page.getByTestId('sel-pad-stack-back-shape')).toHaveValue('roundRect');
  await page.mouse.move(10, 10);
  await shoot(page, 'padstack-editor');
  await page.getByTestId('sel-pad-stack').scrollIntoViewIfNeeded();
  await shoot(page.getByTestId('sel-pad-stack'), 'padstack');
  await close();
});

test('design blocks', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await importBlinky(app, page);
  await page.locator('[data-testid^="tree-doc:"]').filter({ hasText: 'Top sheet' }).dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'schematic');
  await viewerCanvas(page).focus();
  await page.keyboard.press('ControlOrMeta+a');
  await page.getByTestId('action-blocks').click();
  const dialog = page.getByTestId('blocks-dialog');
  await page.getByTestId('block-name').fill('Blinky core');
  await page.getByTestId('block-description').fill('555 timer with LED output and supply');
  await page.getByTestId('block-save').click();
  await expect(page.getByTestId('block-item-0')).toContainText('with layout');
  await page.getByTestId('block-name').fill('LED driver');
  await page.mouse.move(10, 10);
  await shoot(dialog, 'design-blocks');
  await page.getByTestId('block-name').fill('');
  await page.getByTestId('block-place-0').click();
  await expect(dialog).toBeHidden();
  await settle(page);
  await closeToasts(page);
  await page.getByTestId('viewer-fit').click();
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'design-block-schematic');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky/u, hasNotText: 'Top sheet' })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  // The board and the group below it.
  await page.getByTestId('viewer-fit').click();
  await settle(page);
  const view = await viewerCanvas(page).boundingBox();
  await page.mouse.move(
    (view?.x ?? 0) + (view?.width ?? 0) / 2,
    (view?.y ?? 0) + (view?.height ?? 0) * 0.25,
  );
  for (let step = 0; step < 4; step += 1) {
    await page.mouse.wheel(0, 300);
    await page.waitForTimeout(100);
  }
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'design-block-board');
  await close();
});

test('blind and micro vias', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const board = readBoardJson('Blinky');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // The design rules allow blind, buried and microvias.
  await page.getByTestId('board-rules').click();
  const rules = page.getByTestId('rules-dialog');
  await page.getByTestId('rules-tab-constraints').click();
  await page.getByTestId('constraint-allowBlindBuriedVias').check();
  await page.getByTestId('constraint-allowMicroVias').check();
  await shoot(rules, 'vias-rules');
  await page.getByTestId('rules-save').click();
  await expect(rules).toBeHidden();

  // A route from a pad of R3 that goes on in the second inner layer
  // through a blind via.
  await page.getByTestId('board-tool-route').click();
  await page.getByTestId('board-via-type').selectOption('blind');
  const r3 = board.footprints.find((f) => f.designator === 'R3');
  const pad = r3?.pads.find((p) => p.number === '2');
  if (r3 === undefined || pad === undefined) {
    throw new Error('no R3 in the blinky board');
  }
  const origin: Point = [r3.at[0] + pad.at[0], r3.at[1] + pad.at[1]];
  const corner: Point = [origin[0] + 2.54 * MM, origin[1] - 2.54 * MM];
  const end: Point = [corner[0] + 3.81 * MM, corner[1]];
  await zoomAt(page, corner, 2);
  await viewerCanvas(page).focus();
  await page.keyboard.press('x');
  await clickPoint(page, origin);
  await expect(page.getByTestId('route-status')).toBeVisible();
  const [cx, cy] = await pointAt(page, corner);
  await previewReaches(page, cx, cy);
  await page.mouse.click(cx, cy);
  await page.getByTestId('board-layer').selectOption('cu.in2');
  await expect(page.getByTestId('board-layer')).toHaveValue('cu.in2');
  const [ex, ey] = await toScreen(viewerCanvas(page), end);
  await page.mouse.move(ex, ey, { steps: 6 });
  await previewReaches(page, ex, ey);
  await settle(page);
  await shoot(page, 'vias-routing');
  await page.mouse.click(ex, ey);
  await page.keyboard.press('Enter');
  await edited(page, /Route/u);
  // The GND plane on the first inner layer clears around the via.
  await page.getByTestId('board-fill').click();
  await edited(page, /Fill/u);

  // The via in the inspector: its layers and type.
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('board-tool-select')).toHaveAttribute('aria-pressed', 'true');
  // A click on free board space ends the selection of the new route.
  await clickPoint(page, [corner[0] - 2 * MM, corner[1] - 6 * MM]);
  // Beside the track ends, on the via's ring.
  await clickPoint(page, [corner[0] - 0.15 * MM, corner[1] - 0.2 * MM]);
  await expect(page.getByTestId('board-prop-via-type')).toContainText('Blind');
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.getByTestId('inspector'), 'vias-properties');
  await close();
});

test('push and shove', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // A new track from the right pushes the /OUT track aside.
  await page.getByTestId('board-tool-route').click();
  await page.getByTestId('board-route-mode').selectOption('shove');
  const from: Point = [133 * MM, 100 * MM];
  const to: Point = [128.5 * MM, 100 * MM];
  await zoomAt(page, [130 * MM, 100 * MM], 2);
  await viewerCanvas(page).focus();
  await page.keyboard.press('x');
  await clickPoint(page, from);
  await expect(page.getByTestId('route-status')).toBeVisible();
  const [tx, ty] = await pointAt(page, to);
  await previewReaches(page, tx, ty);
  await expect(page.getByTestId('edit-preview')).not.toHaveCount(0);
  await settle(page);
  await shoot(page, 'shove-routing');
  await page.mouse.click(tx, ty);
  await page.keyboard.press('Enter');
  await edited(page, /Route/u);
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'shove-result');
  await close();
});

test('layout routing', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await importBlinky(app, page);
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // Arc corners: a route with a 2 mm radius in the free part of the board.
  await page.getByTestId('board-tool-route').click();
  await page.getByTestId('board-arcs').click();
  const radius = page.getByTestId('board-arc-radius');
  await radius.fill('2');
  await radius.press('Enter');
  await zoomAt(page, [116 * MM, 85 * MM], 3);
  await viewerCanvas(page).focus();
  await page.keyboard.press('x');
  await clickPoint(page, [112.5 * MM, 82.5 * MM]);
  await expect(page.getByTestId('route-status')).toContainText('arcs');
  const [tx, ty] = await pointAt(page, [120 * MM, 87.5 * MM]);
  await previewReaches(page, tx, ty);
  await expect(page.getByTestId('route-preview')).toHaveAttribute('data-arcs', 'true');
  await settle(page);
  await shoot(page, 'arcs-routing');
  await page.mouse.click(tx, ty);
  await page.keyboard.press('Enter');
  await edited(page, /Route/u);
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');

  // Round the corners of every track on the board.
  await boardTool(page, 'board-round-corners');
  const roundDialog = page.getByTestId('round-corners-dialog');
  await page.getByTestId('round-corners-scope').selectOption('board');
  await page.getByTestId('round-corners-radius').fill('1');
  await page.getByTestId('round-corners-radius').press('Enter');
  await expect(page.getByTestId('round-corners-summary')).toContainText('corners get the radius');
  await shoot(roundDialog, 'round-corners-dialog');
  await page.getByTestId('round-corners-apply').click();
  await edited(page, /Round corners/u);
  await closeToasts(page);
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.getByTestId('viewer-fit').click();
  await settle(page);
  await zoomAt(page, [116 * MM, 100 * MM], 2);
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'arcs-result');
  await close();

  // The routing demo: a BGA, a QFN, a header, placed but not routed.
  const folder = join(PROJECTS, 'Routing demo');
  execFileSync(ewerkBinary(), ['synth', 'routing', folder]);
  const demo = await start({ settings: { theme: 'light' } });
  const p = demo.page;
  await p.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(demo.app, join(folder, 'Routing demo.ewproj'));
  await p.getByTestId('open-project').click();
  await expect(p.getByTestId('project-title')).toHaveText('Routing demo');
  await p
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Board$/u })
    .dblclick();
  await settle(p);
  await expect(p.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  await p.mouse.move(10, 10);
  await settle(p);
  await shoot(p.locator('.viewer__area'), 'routing-demo-board');

  // Fan-out of the BGA and the QFN.
  await clickPoint(p, [16 * MM, 22 * MM]);
  await p.keyboard.down('Shift');
  await clickPoint(p, [38 * MM, 22 * MM]);
  await p.keyboard.up('Shift');
  await boardTool(p, 'board-fanout');
  const fanout = p.getByTestId('fanout-dialog');
  await expect(p.getByTestId('fanout-part-U1')).toContainText('Grid');
  await expect(p.getByTestId('fanout-part-U2')).toContainText('Rows');
  await shoot(fanout, 'fanout-dialog');
  await p.getByTestId('fanout-apply').click();
  await edited(p, /Fan out/u);
  await closeToasts(p);
  await zoomAt(p, [16 * MM, 22 * MM], 4);
  await p.mouse.move(10, 10);
  await settle(p);
  await shoot(p.locator('.viewer__area'), 'fanout-bga');
  await p.getByTestId('viewer-fit').click();
  await settle(p);
  await zoomAt(p, [38 * MM, 22 * MM], 4);
  await p.mouse.move(10, 10);
  await settle(p);
  await shoot(p.locator('.viewer__area'), 'fanout-qfn');
  await p.getByTestId('toolbar-undo').click();
  await settle(p);

  // A bus: the right column of the BGA to the left side of the QFN.
  await p.getByTestId('viewer-fit').click();
  await settle(p);
  await zoomAt(p, [27 * MM, 22 * MM], 3);
  await viewerCanvas(p).focus();
  await p.keyboard.press('Escape');
  await p.keyboard.press('7');
  for (let row = 0; row < 6; row += 1) {
    await clickPoint(p, [18.5 * MM, (19.5 + row) * MM]);
  }
  await expect(p.getByTestId('bus-start')).toHaveCount(6);
  await clickPoint(p, [22.5 * MM, 22.5 * MM]);
  await expect(p.getByTestId('bus-status')).toContainText('bus of 6 tracks');
  await pointAt(p, [36.05 * MM, 20.75 * MM]);
  await expect(p.getByTestId('bus-preview')).toHaveCount(6);
  await expect(p.getByTestId('bus-preview').first()).toHaveAttribute('data-landed', 'true');
  await settle(p);
  await shoot(p, 'bus-routing');
  await clickPoint(p, [36.05 * MM, 20.75 * MM]);
  await edited(p, /Route/u);
  await viewerCanvas(p).focus();
  await p.keyboard.press('Escape');
  await p.keyboard.press('Escape');
  await p.mouse.move(10, 10);
  await settle(p);
  await shoot(p.locator('.viewer__area'), 'bus-result');

  // The built-in autorouter routes the rest.
  await p.getByTestId('board-autorouter').click();
  const router = p.getByTestId('autorouter-dialog');
  await expect(p.getByTestId('autoroute-builtin')).toBeVisible();
  await shoot(router, 'autorouter-builtin');
  await p.getByTestId('autoroute-start').click();
  await expect(p.getByTestId('autoroute-result')).toContainText('connections routed', {
    timeout: 120_000,
  });
  await shoot(router, 'autorouter-done');
  await p.getByTestId('autoroute-apply').click();
  await edited(p, /Route automatically/u);
  await closeToasts(p);
  await viewerCanvas(p).focus();
  await p.keyboard.press('Escape');
  await p.getByTestId('viewer-fit').click();
  await p.mouse.move(10, 10);
  await settle(p);
  await shoot(p.locator('.viewer__area'), 'autorouter-board');
  await demo.close();
});

test('impedance', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 1000 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // Two net classes with controlled impedance.
  await page.getByTestId('board-rules').click();
  const rules = page.getByTestId('rules-dialog');
  await expect(page.getByTestId('class-name-0')).toHaveValue('Default');
  const first = await page.locator('[data-testid^="class-name-"]').count();
  for (const [offset, name] of [
    [0, 'USB'],
    [1, 'RF'],
  ] as const) {
    await page.getByTestId('class-add').click();
    const field = page.getByTestId(`class-name-${(first + offset).toString()}`);
    await field.fill(name);
    await field.press('Enter');
  }

  // Beginner mode: pick the interfaces, the sizes follow.
  await page.getByTestId('rules-tab-impedance').click();
  await page.getByTestId(`impedance-class-${first.toString()}`).selectOption('usb2');
  await page.getByTestId(`impedance-class-${(first + 1).toString()}`).selectOption('rf50');
  await expect(page.getByTestId('impedance-status-1-0')).toHaveText('Computed');
  await shoot(rules, 'impedance-beginner');
  await page.getByTestId('rules-save').click();
  await expect(rules).toBeHidden();

  // The working mode in the settings.
  await page.getByTestId('open-settings').click();
  await page.getByTestId('setting-work-mode').selectOption('advanced');
  await shoot(page.getByTestId('settings-dialog'), 'impedance-work-mode');
  await page.keyboard.press('Escape');

  // Advanced mode: the RF width set by hand on the top layer.
  await page.getByTestId('board-rules').click();
  await page.getByTestId('rules-tab-impedance').click();
  await expect(page.getByTestId('impedance-advanced')).toBeVisible();
  const width = page.getByTestId('impedance-width-1-0');
  await width.fill('0.35');
  await width.press('Enter');
  await expect(page.getByTestId('impedance-status-1-0')).toHaveText('Set by hand');
  await shoot(rules, 'impedance-advanced');
  const calc = page.getByTestId('calc-width');
  await calc.fill('0.3');
  await calc.press('Enter');
  await page.getByTestId('calc-layer').selectOption('cu.in1');
  await expect(page.getByTestId('calc-result')).toContainText('Ω');
  await page.getByTestId('impedance-calculator').scrollIntoViewIfNeeded();
  await shoot(rules, 'impedance-calculator');
  await close();
});

test('differential pairs', async () => {
  test.setTimeout(180_000);
  freshProjects();
  // The blinky board with two nets of U1 renamed to a USB pair.
  const kicad = '/tmp/ElectronicWerk/KiCad/usb-pair';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const pcbFile = join(kicad, 'blinky.kicad_pcb');
  writeFileSync(
    pcbFile,
    readFileSync(pcbFile, 'utf8')
      .replaceAll('"/TRIG"', '"USB_DP"')
      .replaceAll('"/OUT"', '"USB_DN"'),
  );
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('USB');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const board = readBoardJson('USB');
  await page.locator('[data-testid^="tree-doc:"]').filter({ hasText: /^USB$/u }).dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // A USB class: USB_DP and USB_DN, USB 2.0 impedance.
  await page.getByTestId('board-rules').click();
  const rules = page.getByTestId('rules-dialog');
  await expect(page.getByTestId('class-name-0')).toHaveValue('Default');
  const index = await page.locator('[data-testid^="class-name-"]').count();
  await page.getByTestId('class-add').click();
  const name = page.getByTestId(`class-name-${index.toString()}`);
  await name.fill('USB');
  await name.press('Enter');
  await page.getByTestId('assignment-add').click();
  const assignments = await page.locator('[data-testid^="assignment-pattern-"]').count();
  const pattern = page.getByTestId(`assignment-pattern-${(assignments - 1).toString()}`);
  await pattern.fill('USB_D?');
  await pattern.press('Enter');
  await page.getByTestId(`assignment-class-${(assignments - 1).toString()}`).selectOption('USB');
  await page.getByTestId('rules-tab-impedance').click();
  await page.getByTestId(`impedance-class-${index.toString()}`).selectOption('usb2');
  await expect(page.getByTestId('impedance-status-0-0')).toHaveText('Computed');
  await page.getByTestId('rules-save').click();
  await expect(rules).toBeHidden();

  // From U1 pin 2 (USB_DP) to the left, both tracks together.
  const u1 = board.footprints.find((f) => f.designator === 'U1');
  const pad = u1?.pads.find((p) => p.number === '2');
  if (u1 === undefined || pad === undefined) {
    throw new Error('no U1 in the blinky board');
  }
  const origin: Point = [u1.at[0] + pad.at[0], u1.at[1] + pad.at[1]];
  const corner: Point = [origin[0] - 3.75 * MM, origin[1] + 2.5 * MM];
  const end: Point = [origin[0] - 8.75 * MM, origin[1] + 2.5 * MM];
  await zoomAt(page, corner, 2);
  await viewerCanvas(page).focus();
  await page.keyboard.press('6');
  await clickPoint(page, origin);
  await expect(page.getByTestId('route-status')).toContainText('USB_DP / USB_DN');
  const [cx, cy] = await pointAt(page, corner);
  await page.mouse.move(cx, cy, { steps: 5 });
  await expect(page.getByTestId('pair-preview')).toHaveCount(1);
  await settle(page);
  await page.mouse.click(cx, cy);
  const [ex, ey] = await pointAt(page, end);
  await page.mouse.move(ex, ey, { steps: 5 });
  await settle(page);
  await shoot(page, 'pairs-routing');
  await page.mouse.click(ex, ey);
  await page.keyboard.press('Enter');
  await edited(page, /Route/u);
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'pairs-result');
  await close();
});

test('length matching', async () => {
  test.setTimeout(180_000);
  freshProjects();
  // The blinky board with two nets of U1 renamed to a USB pair of
  // different lengths.
  const kicad = '/tmp/ElectronicWerk/KiCad/usb-skew';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const pcbFile = join(kicad, 'blinky.kicad_pcb');
  writeFileSync(
    pcbFile,
    readFileSync(pcbFile, 'utf8')
      .replaceAll('"/TRIG"', '"USB_DP"')
      .replaceAll('"/OUT"', '"USB_DN"'),
  );
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 1000 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Skew');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Skew$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // A USB class (USB 2.0 in the beginner mode sets its skew), and a bus group.
  await page.getByTestId('board-rules').click();
  const rules = page.getByTestId('rules-dialog');
  await expect(page.getByTestId('class-name-0')).toHaveValue('Default');
  const index = await page.locator('[data-testid^="class-name-"]').count();
  await page.getByTestId('class-add').click();
  const name = page.getByTestId(`class-name-${index.toString()}`);
  await name.fill('USB');
  await name.press('Enter');
  await page.getByTestId('assignment-add').click();
  const assignments = await page.locator('[data-testid^="assignment-pattern-"]').count();
  const pattern = page.getByTestId(`assignment-pattern-${(assignments - 1).toString()}`);
  await pattern.fill('USB_D?');
  await pattern.press('Enter');
  await page.getByTestId(`assignment-class-${(assignments - 1).toString()}`).selectOption('USB');
  await page.getByTestId('rules-tab-impedance').click();
  await page.getByTestId(`impedance-class-${index.toString()}`).selectOption('usb2');
  await expect(page.getByTestId('impedance-status-0-0')).toHaveText('Computed');
  await page.getByTestId('rules-tab-lengths').click();
  await expect(page.getByTestId(`class-maxSkew-${index.toString()}`)).toHaveValue('1.25');
  await page.getByTestId('group-add').click();
  const group = page.getByTestId('group-name-0');
  await group.fill('Data bus');
  await group.press('Enter');
  const nets = page.getByTestId('group-nets-0');
  await nets.fill('D0 D1 D2 D3');
  await nets.press('Enter');
  await shoot(rules, 'lengths-rules');
  await page.getByTestId('group-remove-0').click();
  await page.getByTestId('rules-save').click();
  await expect(rules).toBeHidden();

  // The report, then matched.
  await boardTool(page, 'board-lengths');
  const dialog = page.getByTestId('lengths-dialog');
  await expect(page.getByTestId('lengths-pair-status-0')).toHaveText('Too much skew');
  await shoot(dialog, 'lengths-report');
  await page.getByTestId('lengths-match').click();
  await expect(page.getByTestId('lengths-pair-status-0')).toHaveText('OK');
  await shoot(dialog, 'lengths-matched');
  await dialog.getByRole('button', { name: 'Close', exact: true }).last().click();
  await closeToasts(page);

  // The meanders on the board.
  const board = readBoardJson('Skew') as BoardJson & {
    nets: { id: string; name: string }[];
    tracks: { net?: string; start: Point; end: Point }[];
  };
  const dp = board.nets.find((n) => n.name === 'USB_DP')?.id;
  const points = board.tracks.filter((t) => t.net === dp).flatMap((t) => [t.start, t.end]);
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => p[1]);
  await zoomAt(
    page,
    [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2],
    2,
  );
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'lengths-meanders');
  await close();
});

test('teardrops', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light', workMode: 'advanced' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const board = readBoardJson('Blinky');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  await boardTool(page, 'board-teardrops');
  const dialog = page.getByTestId('teardrop-dialog');
  await expect(page.getByTestId('teardrop-settings')).toBeVisible();
  await shoot(dialog, 'teardrops-dialog');
  await page.getByTestId('teardrops-add').click();
  await expect(dialog).toBeHidden();
  await closeToasts(page);

  // Around U1 and R3, where the tracks meet the pads.
  const u1 = board.footprints.find((f) => f.designator === 'U1');
  if (u1 === undefined) {
    throw new Error('no U1 in the blinky board');
  }
  await zoomAt(page, [u1.at[0] + 4 * MM, u1.at[1]], 3);
  await viewerCanvas(page).focus();
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'teardrops-board');
  await close();
});

test('board improvements', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  // Narrow tracks and hidden designators, as an autorouter and a crowded
  // board leave them.
  const pcbFile = join(kicad, 'blinky.kicad_pcb');
  const text = readFileSync(pcbFile, 'utf8')
    .replace(/\(width 0\.25\)/gu, '(width 0.15)')
    .replace(
      /(\(property "Reference" "(?:R1|R2|C1|R3)" \(at [^)]*\) \(layer "F\.SilkS"\))/gu,
      '$1 (hide yes)',
    );
  writeFileSync(pcbFile, text);
  const { app, page, close } = await start({ settings: { theme: 'light', workMode: 'advanced' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const board = readBoardJson('Blinky');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  const command = async (name: string): Promise<void> => {
    await page.keyboard.press('ControlOrMeta+Shift+P');
    await page.getByTestId('command-input').fill(name);
    await page.keyboard.press('Enter');
  };

  // Placing the hidden designators beside their parts.
  const r1 = board.footprints.find((f) => f.designator === 'R1');
  if (r1 === undefined) {
    throw new Error('no R1 in the blinky board');
  }
  await zoomAt(page, [r1.at[0] + 3 * MM, r1.at[1] - 2 * MM], 3);
  await command('place designators');
  await expect(page.getByTestId('notice').last()).toContainText('designators placed');
  await viewerCanvas(page).focus();
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'place-designators');
  await closeToasts(page);

  // Widening the narrow tracks to their class width.
  await command('widen tracks');
  await expect(page.getByTestId('notice').last()).toContainText('widened');
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'widen-tracks');
  await closeToasts(page);

  // The current capacity: 2 A for the power class.
  await page.getByTestId('board-rules').click();
  const rules = page.getByTestId('rules-dialog');
  await expect(page.getByTestId('class-name-1')).toHaveValue('Power');
  await page.getByTestId('class-current-1').fill('2');
  await page.getByTestId('class-current-1').press('Enter');
  await page.mouse.move(10, 10);
  await shoot(rules, 'current-capacity-classes');
  await page.getByTestId('rules-save').click();
  await expect(rules).toBeHidden();
  await page.getByTestId('board-drc').click();
  const hot = page.getByTestId('drc-finding-track-current').first();
  await expect(hot).toBeVisible();
  // The demo board has shorts on purpose: the current findings to the top.
  await hot.evaluate((element) => {
    element.scrollIntoView({ block: 'start' });
  });
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('drc-panel'), 'current-capacity-findings');
  await close();
});

test('handling', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const suppliers = await startSupplierServer();
  const { page, close } = await start({
    settings: { theme: 'light' },
    env: { EW_SUPPLIER_BASE: suppliers.url },
  });
  await createProjectWithWizard(page, 'LED board');
  const canvas = await openDocument(page, 'Root');
  await page.getByTestId('guide-close').click();

  // Basic parts by value in the symbol chooser.
  const resistor: Point = [60.96 * MM, 152.4 * MM];
  const led: Point = [91.44 * MM, 152.4 * MM];
  await zoomAt(page, [76 * MM, 150 * MM], 4);
  const place = async (text: string, at: Point, last = false): Promise<void> => {
    await canvas.focus();
    await page.keyboard.press('a');
    await page.getByTestId('chooser-search').fill(text);
    await expect(page.getByTestId('chooser-quick-part')).toBeVisible();
    if (last) {
      await page.mouse.move(10, 10);
      await shoot(page.getByTestId('symbol-chooser'), 'schematic-quick-part');
    }
    await page.getByTestId('chooser-search').press('Enter');
    await expect(page.getByTestId('symbol-chooser')).toBeHidden();
    const [x, y] = await toScreen(canvas, at);
    await page.mouse.move(x, y);
    await page.mouse.click(x, y);
    await page.keyboard.press('Escape');
  };
  await place('LED red', led);
  await place('10k 0603', resistor, true);
  await place('10k 0603', [60.96 * MM, 139.7 * MM]);
  await place('4k7 0603', [76.2 * MM, 139.7 * MM]);
  await place('10k 0603', [91.44 * MM, 139.7 * MM]);
  await settle(page);

  // The parts table: the three 10 kΩ resistors share a row.
  await page.getByTestId('action-parts-table').click();
  await expect(page.getByTestId('parts-table')).toBeVisible();
  await page.getByTestId('parts-MPN-R1').fill('RC0603FR-0710KL');
  await page.getByTestId('parts-Manufacturer-R1').fill('Yageo');
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('parts-table'), 'parts-table');
  await page.getByTestId('parts-table-apply').click();
  await expect(page.getByTestId('parts-table')).toBeHidden();

  // Prices and stock with the keys of the settings (a stand-in for the APIs).
  await page.getByTestId('open-settings').click();
  await page.getByTestId('supplier-settings').locator('summary').click();
  await page.getByTestId('supplier-mouser-key').fill('mouser-key');
  await page.getByTestId('supplier-digikey-id').fill('client-id');
  await page.getByTestId('supplier-digikey-secret').fill('client-secret');
  await page.getByTestId('supplier-save').click();
  await page.getByTestId('supplier-settings').scrollIntoViewIfNeeded();
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('supplier-settings'), 'settings-suppliers');
  await page.keyboard.press('Escape');
  await page.getByTestId('action-parts-table').click();
  await page.getByTestId('parts-table-boards').fill('10');
  await page.getByTestId('parts-table-prices').click();
  await expect(page.getByTestId('parts-offer-603-RC0603FR-0710KL')).toBeVisible();
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('parts-table'), 'parts-table-prices');
  await page.keyboard.press('Escape');

  // The context menu of a part.
  const [rx, ry] = await toScreen(canvas, resistor);
  await page.mouse.click(rx, ry, { button: 'right' });
  await expect(page.getByTestId('canvas-menu')).toBeVisible();
  await page.getByTestId('canvas-menu-rotate').hover();
  await shoot(page.locator('.workspace__main'), 'schematic-context-menu');
  await page.keyboard.press('Escape');

  // The key overview.
  await canvas.focus();
  await page.keyboard.press('?');
  await expect(page.getByTestId('shortcut-help')).toBeVisible();
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('shortcut-help'), 'shortcut-overview');
  await page.keyboard.press('Escape');

  // The board: its guide, the Tools menu, arranging and the context menu.
  await openDocument(page, 'LED board');
  await expect(page.getByTestId('board-guide')).toBeVisible();
  await page.getByTestId('board-update').click();
  await page.getByTestId('sync-apply').click();
  await expect(page.getByTestId('board-guide-update')).toHaveAttribute('data-done', 'true');
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.getByTestId('viewer-fit').click();
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'board-guide');
  await page.getByTestId('board-tools').click();
  await expect(page.getByTestId('board-tools-menu')).toBeVisible();
  await page.getByTestId('board-arrange-parts').hover();
  await shoot(page.locator('.workspace__main'), 'layout-tools-menu');
  await page.getByTestId('board-arrange-parts').click();
  await expect(page.getByTestId('board-guide-place')).toHaveAttribute('data-done', 'true');
  await closeToasts(page);
  await page.getByTestId('viewer-fit').click();
  await settle(page);
  const box = await viewerCanvas(page).boundingBox();
  await page.mouse.click((box?.x ?? 0) + 120, (box?.y ?? 0) + (box?.height ?? 400) - 120, {
    button: 'right',
  });
  await expect(page.getByTestId('canvas-menu')).toBeVisible();
  await page.getByTestId('canvas-menu-arrange').hover();
  await shoot(page.locator('.workspace__main'), 'layout-context-menu');
  await page.keyboard.press('Escape');

  // Alignment guides: D1 dragged next to the resistors snaps to their line.
  await page.getByTestId('toolbar-save').click();
  await expect(page.getByTestId('toolbar-save')).toBeDisabled();
  const arranged = readBoardJson('LED board');
  const r1 = arranged.footprints.find((f) => f.designator === 'R1');
  const d1 = arranged.footprints.find((f) => f.designator === 'D1');
  if (r1 === undefined || d1 === undefined) {
    throw new Error('R1 and D1 on the board');
  }
  await zoomAt(page, [r1.at[0], r1.at[1]], 2);
  const [dx, dy] = await toScreen(viewerCanvas(page), [d1.at[0], d1.at[1]]);
  // Below R1, 2 px off its centre line: it snaps onto the line.
  const [tx, ty] = await toScreen(viewerCanvas(page), [r1.at[0], r1.at[1] - 4 * MM]);
  await page.mouse.move(dx, dy);
  await page.mouse.down();
  await page.mouse.move(tx + 2, ty, { steps: 8 });
  // A guide line has no width of its own: it is there, not "visible".
  await expect(
    page.getByTestId('align-guide-x').or(page.getByTestId('align-guide-y')).first(),
  ).toBeAttached();
  await shoot(page.locator('.viewer__area'), 'align-guides');
  await page.mouse.up();

  // Parts without a 3D model get a body made from their footprint.
  await page.getByTestId('viewer-open-3d').click();
  await expect(page.locator('[data-testid="view3d-canvas"][data-ready="true"]')).toBeVisible({
    timeout: 30_000,
  });
  // Closer to the parts, which sit at the far corner of the board.
  const view = await page.getByTestId('view3d-canvas').boundingBox();
  await page.mouse.move(
    (view?.x ?? 0) + (view?.width ?? 0) * 0.47,
    (view?.y ?? 0) + (view?.height ?? 0) * 0.3,
  );
  for (let i = 0; i < 10; i += 1) {
    await page.mouse.wheel(0, -300);
    await page.waitForTimeout(80);
  }
  await page.waitForTimeout(1500);
  await shoot(page.locator('.workspace__main'), 'view3d-generated');
  await page
    .locator('[data-testid^="tab-"]', { hasText: /^LED board$/u })
    .first()
    .click();

  // The sheet beside the board.
  await page.getByTestId('split-toggle').click();
  await expect(page.getByTestId('split-view')).toBeVisible();
  await page.getByTestId('viewer-fit').first().click();
  await page.mouse.move(10, 10);
  await page.waitForTimeout(600);
  await shoot(page.locator('.workspace__main'), 'split-view');
  await page.getByTestId('split-toggle').click();
  await close();
  await suppliers.close();
});

test('power distribution', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const folder = join(PROJECTS, 'Power demo');
  execFileSync(ewerkBinary(), ['synth', 'power', folder]);
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(folder, 'Power demo.ewproj'));
  await page.getByTestId('open-project').click();
  await expect(page.getByTestId('project-title')).toHaveText('Power demo');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Board$/u })
    .dblclick();
  await settle(page);
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'power-board');

  // +5V: the connector feeds three ICs; the driver draws 1.5 A.
  await boardTool(page, 'board-power');
  const dialog = page.getByTestId('power-dialog');
  await expect(page.getByTestId('power-net')).toHaveValue('+5V');
  for (const [pad, current] of [
    ['U1-1', '300'],
    ['U2-1', '1500'],
    ['U3-1', '20'],
  ] as const) {
    await page.getByTestId(`power-load-${pad}`).fill(current);
    await page.getByTestId(`power-load-${pad}`).press('Enter');
  }
  await page.getByTestId('power-run').click();
  await expect(page.getByTestId('power-picture')).toBeVisible();
  await page.mouse.move(10, 10);
  await shoot(dialog, 'power-dialog');

  // The ground pour on the bottom side.
  await page.getByTestId('power-net').selectOption('GND');
  await expect(page.getByTestId('power-source')).toHaveValue('J1.2');
  for (const [pad, current] of [
    ['U1-4', '300'],
    ['U2-4', '1500'],
    ['U3-4', '20'],
  ] as const) {
    await page.getByTestId(`power-load-${pad}`).fill(current);
    await page.getByTestId(`power-load-${pad}`).press('Enter');
  }
  await page.getByTestId('power-run').click();
  await page.getByTestId('power-layer-cu.bottom').click();
  await expect(page.getByTestId('power-picture')).toHaveAttribute('alt', /Bottom/u);
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('power-results'), 'power-ground');

  // Show: the thin track on the board.
  await page.getByTestId('power-show-0').click();
  await expect(dialog).toBeHidden();
  await settle(page);
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'power-show');
  await close();
});

test('rigid-flex', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const folder = join(PROJECTS, 'Rigid-flex demo');
  execFileSync(ewerkBinary(), ['synth', 'rigidflex', folder]);
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(folder, 'Rigid-flex demo.ewproj'));
  await page.getByTestId('open-project').click();
  await expect(page.getByTestId('project-title')).toHaveText('Rigid-flex demo');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Board$/u })
    .dblclick();
  await settle(page);
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'rigidflex-board');

  // The strip's settings.
  const canvas = viewerCanvas(page);
  // A free spot of the strip (the tracks run at 8.65 to 21.35 mm).
  const [sx, sy] = await toScreen(canvas, [40 * MM, 7.2 * MM]);
  await page.mouse.dblclick(sx, sy);
  const dialog = page.getByTestId('zone-dialog');
  await expect(dialog).toContainText('Flexible part');
  await shoot(dialog, 'rigidflex-dialog');
  await page.keyboard.press('Escape');

  // A second flexible part over the header J1: the check finds it all.
  await boardTool(page, 'board-flex');
  for (const [x, y] of [
    [6, 2],
    [14, 2],
    [14, 28],
    [6, 28],
  ] as const) {
    const [px, py] = await toScreen(canvas, [x * MM, y * MM]);
    await page.mouse.click(px, py);
  }
  await page.keyboard.press('Enter');
  await page.getByTestId('zone-save').click();
  await page.getByTestId('board-drc').click();
  await expect(page.getByTestId('drc-finding-flex-part')).toBeVisible();
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('drc-panel'), 'rigidflex-drc');
  await page.getByTestId('toolbar-undo').click();
  await settle(page);

  // In 3D: the strip is thin and of polyimide.
  await page.getByTestId('viewer-open-3d').click();
  const view = page.locator('[data-testid="view3d-canvas"][data-ready="true"]');
  await expect(view).toBeVisible({ timeout: 60_000 });
  await page.waitForTimeout(500);
  await page.mouse.move(10, 10);
  await shoot(page.locator('.view3d'), 'rigidflex-3d');
  await close();
});

test('stitching vias', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light', workMode: 'advanced' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const board = readBoardJson('Blinky') as BoardJson & {
    nets: { id: string; name: string }[];
    tracks: { id: string; net?: string; layer: string; start: Point; end: Point }[];
  };
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // A fence along the /OUT tracks on the top.
  const out = board.nets.find((n) => n.name === '/OUT')?.id;
  const tracks = board.tracks.filter((t) => t.net === out && t.layer === 'cu.top');
  const ends = tracks.flatMap((t) => [t.start, t.end]);
  const xs = ends.map((p) => p[0]);
  const ys = ends.map((p) => p[1]);
  await zoomAt(
    page,
    [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2],
    2,
  );
  for (const [index, track] of tracks.entries()) {
    const middle: Point = [
      (track.start[0] + track.end[0]) / 2,
      (track.start[1] + track.end[1]) / 2,
    ];
    if (index > 0) {
      await page.keyboard.down('Shift');
    }
    await clickPoint(page, middle);
    await page.keyboard.up('Shift');
  }
  await boardTool(page, 'board-stitch');
  const dialog = page.getByTestId('stitch-dialog');
  await expect(page.getByTestId('stitch-tracks')).toBeVisible();
  const pitch = page.getByTestId('stitch-pitch');
  await pitch.fill('1.5');
  await pitch.press('Enter');
  await shoot(dialog, 'stitch-dialog');
  await page.getByTestId('stitch-add').click();
  await expect(dialog).toBeHidden();
  await closeToasts(page);
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'stitch-fence');
  await close();
});

test('channels and variants', async () => {
  test.setTimeout(180_000);
  freshProjects();
  const folder = join(PROJECTS, 'Channels');
  execFileSync(ewerkBinary(), ['synth', 'channels', folder]);
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(folder, 'Channels.ewproj'));
  await page.getByTestId('open-project').click();
  await expect(page.getByTestId('project-title')).toHaveText('Channels');

  // Variants in the project overview.
  await page.getByTestId('variant-add').click();
  const name = page.getByTestId('variant-name-0');
  await name.fill('Lite');
  await name.press('Enter');
  await expect(page.getByTestId('variant-name-0')).toHaveValue('Lite');
  await expect(page.getByTestId('variant-parts-0')).toBeVisible();
  const description = page.getByTestId('variant-description-0');
  await description.fill('Without the third channel');
  await description.press('Enter');
  for (const part of ['R3', 'C3']) {
    await page.getByTestId(`variant-fitting-${part}`).selectOption('left');
  }
  const value = page.getByTestId('variant-value-C1');
  await value.fill('220n');
  await value.press('Enter');
  await expect(page.getByTestId('variant-0')).toContainText('3 changed parts');
  await page.getByTestId('variants').scrollIntoViewIfNeeded();
  await shoot(page.getByTestId('variants'), 'variants-editor');

  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Fabrication' }).first().dblclick();
  await page.getByTestId('outputs-variant').selectOption('Lite');
  await shoot(page.locator('.outputs__folder'), 'variants-job');

  // The board: channel 1 placed and routed, the others not yet.
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Board$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  await page.mouse.move(10, 10);
  await shoot(page.locator('.viewer__area'), 'channels-before');
  await boardTool(page, 'board-channels');
  const dialog = page.getByTestId('channels-dialog');
  await expect(page.getByTestId('channels-instances')).toBeVisible();
  await shoot(dialog, 'channels-dialog');
  await page.getByTestId('channels-copy').click();
  await expect(dialog).toBeHidden();
  await closeToasts(page);
  await viewerCanvas(page).focus();
  await page.keyboard.press('Escape');
  await page.mouse.move(10, 10);
  await settle(page);
  await shoot(page.locator('.viewer__area'), 'channels-after');
  await close();
});

// --- Part generator (M16) ----------------------------------------------------

/** Waits until the datasheet page is drawn. */
async function pageDrawn(page: Page): Promise<void> {
  await expect(
    page.locator('[data-testid="partgen-viewer"] .partgen-viewer__page[data-ready="true"]'),
  ).toBeVisible({ timeout: 60_000 });
}

/** Opens a datasheet in the part generator from the library editor. */
async function openDatasheet(app: LaunchedApp['app'], page: Page, file: string): Promise<void> {
  await queueDialogAnswer(app, file);
  await page.getByTestId('libedit-datasheet').click();
  await page.getByTestId('partgen-open').click();
  await expect(page.getByTestId('partgen-step-part')).toBeVisible({ timeout: 60_000 });
  await pageDrawn(page);
}

test('part generator', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const sheets = join(PROJECTS, 'Datasheets');
  execFileSync(ewerkBinary(), ['synth', 'datasheets', sheets]);
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 940 });
  await createProjectWithWizard(page, 'Sensor board');
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Library' }).first().dblclick();
  await expect(page.getByTestId('library-editor')).toBeVisible();
  await shoot(page, 'partgen-entry');

  await page.getByTestId('libedit-datasheet').click();
  await expect(page.getByTestId('partgen-open')).toBeVisible();
  await shoot(page.getByTestId('partgen'), 'partgen-start');
  await page.getByTestId('partgen-close').click();

  // Step 1: the part, read from the title page.
  await openDatasheet(app, page, join(sheets, 'ew7021.pdf'));
  await page.getByTestId('partgen-name-source').click();
  await pageDrawn(page);
  await shoot(page.getByTestId('partgen'), 'partgen-part');
  await page.getByTestId('partgen-agent').locator('summary').click();
  await page.getByTestId('partgen-agent-save').click();
  await expect(page.getByTestId('partgen-agent-status')).toContainText('.part.json');
  await shoot(page.getByTestId('partgen-agent'), 'partgen-agent');

  // Step 2: packages and dimensions, a value shown in the datasheet.
  await page.getByTestId('partgen-tab-package').click();
  await page.getByTestId('partgen-package-SOIC-8').click();
  await page.getByTestId('partgen-dim-D-source').click();
  await pageDrawn(page);
  await expect(page.getByTestId('partgen-highlight')).toBeVisible();
  await page.waitForTimeout(2600);
  await shoot(page.getByTestId('partgen'), 'partgen-package');
  await page.getByTestId('partgen-all-dimensions').click();
  await shoot(page.getByTestId('partgen-step-package'), 'partgen-dimensions');

  // Step 3: the pins of the package.
  await page.getByTestId('partgen-tab-pins').click();
  await page.locator('[data-testid^="partgen-pin-source-"]').first().click();
  await pageDrawn(page);
  await page.waitForTimeout(2600);
  await shoot(page.getByTestId('partgen'), 'partgen-pins');

  // Step 4: the result with previews and checks.
  await page.getByTestId('partgen-tab-result').click();
  await expect(page.getByTestId('partgen-symbol').locator('svg')).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId('partgen-model').locator('canvas')).toBeVisible();
  await page.waitForTimeout(4000);
  await shoot(page.getByTestId('partgen'), 'partgen-result');
  await page.getByTestId('partgen-generate').click();
  await expect(page.getByTestId('partgen')).toBeHidden({ timeout: 60_000 });
  await page.waitForTimeout(800);
  await shoot(page, 'partgen-done');
  await closeToasts(page);

  // The same part again: the duplicate check.
  await openDatasheet(app, page, join(sheets, 'ew7021.pdf'));
  await page.getByTestId('partgen-tab-package').click();
  await page.getByTestId('partgen-package-SOIC-8').click();
  await page.getByTestId('partgen-tab-result').click();
  await expect(page.getByTestId('partgen-duplicate')).toBeVisible({ timeout: 60_000 });
  await shoot(page.getByTestId('partgen-step-result'), 'partgen-duplicate');
  await page.getByTestId('partgen-close').click();

  // A QFN with an exposed pad from an encrypted datasheet.
  await openDatasheet(app, page, join(sheets, 'ew4410.pdf'));
  await page.getByTestId('partgen-tab-package').click();
  await page.getByTestId('partgen-package-QFN-32').click();
  await page.getByTestId('partgen-tab-result').click();
  await expect(page.getByTestId('partgen-model').locator('canvas')).toBeVisible({
    timeout: 60_000,
  });
  await page.waitForTimeout(4000);
  await shoot(page.getByTestId('partgen'), 'partgen-qfn');
  await page.getByTestId('partgen-close').click();
  await page.getByTestId('toolbar-save').click();
  await expect(page.getByTestId('toolbar-save')).toBeDisabled();
  await close();

  // The advanced mode: every dimension can be changed.
  const advanced = await start({ settings: { theme: 'light', workMode: 'advanced' } });
  await advanced.page.setViewportSize({ width: 1500, height: 940 });
  await queueDialogAnswer(advanced.app, join(PROJECTS, 'Sensor board', 'Sensor board.ewproj'));
  await advanced.page.getByTestId('open-project').click();
  await expect(advanced.page.getByTestId('workspace')).toBeVisible();
  await advanced.page
    .locator('[data-testid^="tree-doc:"]', { hasText: 'Library' })
    .first()
    .dblclick();
  await openDatasheet(advanced.app, advanced.page, join(sheets, 'ew7021.pdf'));
  await advanced.page.getByTestId('partgen-tab-package').click();
  await advanced.page.getByTestId('partgen-package-DFN-8').click();
  await shoot(advanced.page.getByTestId('partgen-step-package'), 'partgen-advanced');
  await advanced.close();
});

// --- Manufacturing outputs (M8) ----------------------------------------------

/** Every file below a folder, as paths relative to it. */
function filesBelow(dir: string, prefix = ''): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory()
      ? filesBelow(join(dir, entry.name), `${prefix}${entry.name}/`)
      : [`${prefix}${entry.name}`],
  );
}

/** Shows a generated SVG drawing over the window and photographs it. */
async function shootSvg(page: Page, file: string, name: string): Promise<void> {
  const markup = readFileSync(file, 'utf8').replace(/^<\?xml[^>]*>\s*/u, '');
  await page.evaluate((svg) => {
    const frame = document.createElement('div');
    frame.id = 'doc-drawing';
    frame.style.cssText =
      'position:fixed;inset:0;z-index:100000;display:flex;align-items:center;' +
      'justify-content:center;padding:24px;background:#e9ecef';
    const sheet = document.createElement('div');
    sheet.style.cssText =
      'width:100%;height:100%;display:flex;align-items:center;justify-content:center';
    sheet.innerHTML = svg;
    const element = sheet.querySelector('svg');
    if (element !== null) {
      element.style.cssText =
        'max-width:100%;max-height:100%;width:auto;height:100%;background:#fff;' +
        'box-shadow:0 2px 12px rgb(0 0 0 / 25%)';
    }
    frame.appendChild(sheet);
    document.body.appendChild(frame);
  }, markup);
  await shoot(page.locator('#doc-drawing'), name);
  await page.evaluate(() => {
    document.getElementById('doc-drawing')?.remove();
  });
}

test('manufacturing outputs', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  const generated = join(PROJECTS, 'Blinky', 'outputs', 'generated');

  // The output job with the Gerber settings.
  await page.getByTestId('toolbar-outputs').click();
  await expect(page.getByTestId('output-job')).toBeVisible();
  await expect(page.getByTestId('output-settings')).toBeVisible();
  await page.mouse.move(10, 10);
  await shoot(page, 'outputs-job');

  // Generate everything.
  await page.getByTestId('outputs-generate').click();
  const list = page.getByTestId('outputs-list');
  await expect(list.locator('[data-status="done"]')).toHaveCount(10, { timeout: 60_000 });
  await page.locator('.toast__close').first().click();
  await page.mouse.move(10, 10);
  await shoot(page, 'outputs-generated');
  await shoot(page.getByTestId('outputs-results'), 'outputs-results');

  // Settings of the bill of materials, the placement file and a print.
  const settings = page.locator('.outputs__settings');
  await page.getByTestId('output-3').getByRole('button').click();
  await expect(page.getByTestId('output-notes')).toBeVisible();
  await shoot(settings, 'outputs-fabrication-drawing');
  await page.getByTestId('output-4').getByRole('button').click();
  await expect(page.getByTestId('output-bom-preview').locator('tbody tr').first()).toBeVisible();
  await shoot(settings, 'outputs-bom');
  await page.getByTestId('output-5').getByRole('button').click();
  await expect(page.getByTestId('output-placement-style')).toBeVisible();
  await shoot(settings, 'outputs-placement');
  await page.getByTestId('output-8').getByRole('button').click();
  await expect(page.getByTestId('output-content')).toHaveValue('assembly');
  await shoot(settings, 'outputs-print');

  // The interactive BOM for assembling by hand, opened like in a browser.
  await page.getByTestId('output-4').getByRole('button').click();
  await page.getByTestId('output-bom-format').selectOption('interactive');
  await page.getByTestId('output-generate-one').click();
  await expect(page.getByTestId('output-4').locator('[data-status="done"]')).toBeVisible();
  const ibomFile = filesBelow(generated).find((file) => file.endsWith('-ibom.html')) ?? '';
  const ibom = await openHtmlWindow(app, join(generated, ibomFile), { width: 1400, height: 820 });
  const ibomRows = ibom.locator('#rows tr');
  await ibomRows.nth(1).locator('input').check();
  await ibomRows.nth(3).click();
  await ibom.mouse.move(5, 5);
  await ibom.screenshot({ path: join(OUT, 'output-ibom.png'), animations: 'disabled' });
  await ibom.close();

  // A board maker preset.
  await page.getByTestId('outputs-preset').selectOption('jlcpcb');
  await expect(page.getByTestId('outputs-preset-confirm')).toBeVisible();
  await shoot(page.getByTestId('outputs-preset-confirm'), 'outputs-preset');
  await page.getByTestId('outputs-preset-confirm').getByRole('button', { name: 'Cancel' }).click();

  // The Gerber viewer.
  await page.getByTestId('outputs-gerber-viewer').click();
  await expect(page.getByTestId('gerber-canvas')).toHaveAttribute('data-ready', 'true', {
    timeout: 30_000,
  });
  // The inner GND plane covers everything: show the outer layers.
  const eyes = page.getByTestId('gerber-viewer').locator('.layer-list__eye');
  await eyes.nth(1).click();
  await eyes.nth(2).click();
  await page.waitForTimeout(500);
  await page.mouse.move(10, 10);
  await shoot(page, 'gerber-viewer');
  await page.getByTestId('gerber-flip').click();
  await page.waitForTimeout(500);
  await shoot(page.locator('.viewer__main'), 'gerber-viewer-bottom');
  await page.getByTestId('gerber-flip').click();

  // The generated drawings: as SVG for the documentation.
  await page.locator('[data-testid^="tab-"]', { hasText: 'Fabrication' }).first().click();
  await page.getByTestId('output-2').getByRole('button').click();
  await page.getByTestId('output-format').selectOption('svg');
  await page.getByTestId('output-generate-one').click();
  await expect(page.getByTestId('output-2').locator('[data-status="done"]')).toBeVisible();
  await page.getByTestId('output-3').getByRole('button').click();
  await page.getByTestId('output-format').selectOption('svg');
  await page.getByTestId('output-generate-one').click();
  await expect(page.getByTestId('output-3').locator('[data-status="done"]')).toBeVisible();
  const add = async (content: string): Promise<void> => {
    await page.getByTestId('outputs-add').selectOption('svg');
    await page.getByTestId('output-content').selectOption(content);
    await page.getByTestId('output-generate-one').click();
    await expect(list.locator('li').last().locator('[data-status="done"]')).toBeVisible();
  };
  await add('schematic');
  await add('assembly');
  await add('board');
  const files = filesBelow(generated);
  const pick = (pattern: RegExp): string => {
    const found = files.find((file) => pattern.test(file));
    if (found === undefined) {
      throw new Error(`no file matching ${String(pattern)} in ${files.join(', ')}`);
    }
    return join(generated, found);
  };
  await shootSvg(page, pick(/drill-map\.svg$/u), 'output-drill-map');
  await shootSvg(page, pick(/fabrication-drawing\.svg$/u), 'output-fabrication-drawing');
  await shootSvg(page, pick(/schematic-1\.svg$/u), 'output-schematic');
  await shootSvg(page, pick(/assembly-1\.svg$/u), 'output-assembly-top');
  await shootSvg(page, pick(/assembly-2\.svg$/u), 'output-assembly-bottom');
  await shootSvg(page, pick(/layers\.svg$/u), 'output-board-print');
  await close();
});

test('3d view', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1500, height: 900 });
  await queueDialogAnswer(app, join(kicad, 'blinky.kicad_pro'));
  await page.getByTestId('import-kicad').click();
  await page.getByTestId('kicad-import-name').fill('Blinky');
  await page.getByTestId('kicad-import-start').click();
  await page
    .getByTestId('import-report')
    .getByRole('button', { name: 'Close', exact: true })
    .last()
    .click();
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');

  // The 3D view next to the layout, with every model loaded.
  await page.getByTestId('viewer-open-3d').click();
  const canvas = page.locator('[data-testid="view3d-canvas"][data-ready="true"]');
  await expect(canvas).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId('view3d-models')).toHaveText(/^(\d+) of \1 models$/u, {
    timeout: 120_000,
  });
  const still = async (): Promise<void> => {
    await page.mouse.move(5, 300);
    await page.waitForTimeout(800);
  };
  await still();
  await shoot(page, 'view3d');
  const view = page.locator('.view3d');

  // Views and projection.
  await page.getByTestId('view3d-views').click();
  await shoot(page.locator('.workspace__main'), 'view3d-views');
  await page.getByTestId('view3d-view-top').click();
  await page.getByTestId('view3d-projection').click();
  await still();
  await shoot(view, 'view3d-top');
  await page.getByTestId('view3d-views').click();
  await page.getByTestId('view3d-view-bottom').click();
  await still();
  await shoot(view, 'view3d-bottom');
  await page.getByTestId('view3d-projection').click();

  // What is shown.
  await page.getByTestId('view3d-view-iso').click();
  await page.getByTestId('view3d-show').click();
  await page.getByTestId('view3d-show-mask').uncheck();
  await page.getByTestId('view3d-show-silk').uncheck();
  await still();
  await shoot(view, 'view3d-show');
  await page.getByTestId('view3d-show-mask').check();
  await page.getByTestId('view3d-show-silk').check();
  await page.getByTestId('view3d-show').click();

  // A section through the SOIC and the pin header.
  await page.getByTestId('view3d-section').click();
  await page.getByTestId('view3d-section-y').check();
  await page.getByTestId('view3d-section-position').fill('0.55');
  await still();
  await shoot(view, 'view3d-section');
  await page.getByTestId('view3d-section-off').check();
  await page.getByTestId('view3d-section').click();

  // Measuring in the top view.
  await page.getByTestId('view3d-views').click();
  await page.getByTestId('view3d-view-top').click();
  await page.getByTestId('view3d-projection').click();
  await page.getByTestId('view3d-measure').click();
  const box = await canvas.boundingBox();
  const cx = (box?.x ?? 0) + (box?.width ?? 0) / 2;
  const cy = (box?.y ?? 0) + (box?.height ?? 0) / 2;
  await page.mouse.click(cx - 220, cy + 120);
  await page.mouse.click(cx + 180, cy - 90);
  await expect(page.getByTestId('view3d-measure-label')).toBeVisible();
  await still();
  await shoot(view, 'view3d-measure');
  await page.keyboard.press('Escape');
  await page.getByTestId('view3d-projection').click();

  // A part selected in the layout editor is selected in 3D too.
  await page.getByTestId('view3d-view-iso').click();
  await page.locator('[role="tab"]', { hasText: /^Blinky$/u }).click();
  await settle(page);
  const board = readBoardJson('Blinky');
  const u1 = board.footprints.find((f) => f.designator === 'U1');
  const [ux, uy] = await toScreen(viewerCanvas(page), u1?.at ?? [0, 0]);
  await page.mouse.click(ux, uy);
  await page.locator('[role="tab"]', { hasText: 'Blinky (3D)' }).click();
  await expect(canvas).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId('view3d-selected')).toContainText('U1');
  await expect(page.getByTestId('view3d-models')).toHaveText(/^(\d+) of \1 models$/u, {
    timeout: 120_000,
  });
  await still();
  await shoot(page, 'view3d-selection');

  // Export.
  await page.getByTestId('view3d-export').click();
  await shoot(page.locator('.workspace__main'), 'view3d-export');
  await page.getByTestId('view3d-export').click();

  // A rendered picture: Full HD, light background, soft shadow.
  await page.getByTestId('view3d-render').click();
  const renderDialog = page.getByTestId('view3d-render-dialog');
  await page.getByTestId('view3d-render-size').selectOption('hd');
  await page.getByTestId('view3d-render-background').selectOption('light');
  await page.getByTestId('view3d-render-quality').selectOption('best');
  await shoot(renderDialog, 'view3d-render-dialog');
  await queueDialogAnswer(app, join(OUT, 'view3d-render.png'));
  await page.getByTestId('view3d-render-start').click();
  await expect(renderDialog).toBeHidden({ timeout: 120_000 });

  // Its own window.
  const opened = app.waitForEvent('window');
  await page.getByTestId('view3d-detach').click();
  const second = await opened;
  await second.setViewportSize({ width: 1100, height: 700 });
  const secondCanvas = second.locator('[data-testid="view3d-canvas"][data-ready="true"]');
  await expect(secondCanvas).toBeVisible({ timeout: 60_000 });
  await expect(second.getByTestId('view3d-models')).toHaveText(/^(\d+) of \1 models$/u, {
    timeout: 120_000,
  });
  await second.mouse.move(5, 300);
  await second.waitForTimeout(800);
  await shoot(second, 'view3d-window');
  await second.close();

  // A 3D model in the output job.
  await page.getByTestId('toolbar-outputs').click();
  await expect(page.getByTestId('output-job')).toBeVisible();
  await page.getByTestId('outputs-add').selectOption('step');
  await expect(page.getByTestId('output-model3d-format')).toBeVisible();
  await page.getByTestId('output-generate-one').click();
  const list = page.getByTestId('outputs-list');
  await expect(list.locator('li').last().locator('[data-status="done"]')).toBeVisible({
    timeout: 60_000,
  });
  await page.mouse.move(10, 10);
  await shoot(page.locator('.outputs__settings'), 'outputs-3d');
  await close();
});

// --- Enclosure (M17) ---------------------------------------------------------

/** An unplated mounting hole for an M2.5 screw, as a board-only footprint. */
function mountingHole(designator: string, at: Point): Record<string, unknown> {
  return {
    type: 'footprint',
    id: crypto.randomUUID(),
    footprint: 'MountingHole_2.7mm_M2.5',
    designator,
    value: 'MountingHole',
    at,
    rotation: 0,
    side: 'top',
    pads: [
      {
        id: crypto.randomUUID(),
        number: '',
        kind: 'npThroughHole',
        shape: 'circle',
        at: [0, 0],
        size: [2_700_000, 2_700_000],
        drill: { diameter: 2_700_000 },
        layers: ['cu.*', 'mask.*'],
      },
    ],
    graphics: [],
    texts: [],
    models: [],
  };
}

test('enclosure', async () => {
  test.setTimeout(400_000);
  freshProjects();
  const kicad = '/tmp/ElectronicWerk/KiCad/blinky';
  rmSync(kicad, { recursive: true, force: true });
  cpSync(KICAD_FIXTURE, kicad, { recursive: true });
  // The blinky board with three mounting holes (made with the command line).
  const project = join(PROJECTS, 'Blinky');
  const ewerk = (...args: string[]): string =>
    execFileSync(ewerkBinary(), args, {
      env: { ...process.env, EW_LIBRARY_DIR: join(PROJECTS, '..', 'no-library') },
      encoding: 'utf8',
    });
  ewerk('import', 'kicad', join(kicad, 'blinky.kicad_pro'), project, '--name', 'Blinky');
  const board = readBoardJson('Blinky') as BoardJson & { id: string };
  const holes: Point[] = [
    [136_500_000, 83_500_000],
    [136_500_000, 106_500_000],
    [103_500_000, 106_500_000],
  ];
  const script = join(PROJECTS, '..', 'holes.json');
  writeFileSync(
    script,
    JSON.stringify([
      {
        method: 'edit.apply',
        params: {
          label: 'add-footprint',
          changes: holes.map((at, i) => ({
            op: 'insert',
            doc: board.id,
            object: mountingHole(`H${String(i + 1)}`, at),
          })),
        },
      },
    ]),
  );
  ewerk('script', script, '--project', project);

  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await queueDialogAnswer(app, join(project, 'Blinky.ewproj'));
  await page.getByTestId('open-project').click();
  await page.getByTestId('workspace').waitFor();
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky$/u })
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  await page.getByTestId('viewer-open-3d').click();
  const canvas = page.locator('[data-testid="view3d-canvas"][data-ready="true"]');
  await expect(canvas).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId('view3d-models')).toHaveText(/^(\d+) of \1 models$/u, {
    timeout: 120_000,
  });
  const view = page.locator('.view3d');
  const panel = page.getByTestId('mech-panel');
  const summary = page.getByTestId('mech-summary');
  const still = async (): Promise<void> => {
    await page.mouse.move(5, 300);
    await page.waitForTimeout(900);
  };

  // The panel, then a box made to fit.
  await page.getByTestId('view3d-mechanical').click();
  await expect(page.getByTestId('mech-empty')).toBeVisible();
  await shoot(panel, 'enclosure-panel-empty');
  await page.getByTestId('mech-box').click();
  await expect(canvas).toHaveAttribute('data-bodies', '2/2', { timeout: 120_000 });
  await expect(summary).toContainText('No collisions', { timeout: 60_000 });
  await page.getByTestId('mech-body').nth(1).click();
  await still();
  await shoot(page, 'enclosure-box');
  await shoot(panel, 'enclosure-panel');

  // Cut open through the front mounting hole: the board on its boss.
  await page.getByTestId('mech-close').click();
  await page.getByTestId('view3d-section').click();
  await page.getByTestId('view3d-section-y').check();
  await page.getByTestId('view3d-section-flip').check();
  await page.getByTestId('view3d-section-position').fill('0.171');
  await page.getByTestId('view3d-section').click();
  await page.getByTestId('view3d-views').click();
  await page.getByTestId('view3d-view-front').click();
  await still();
  await shoot(view, 'enclosure-section');
  await page.getByTestId('view3d-section').click();
  await page.getByTestId('view3d-section-flip').uncheck();
  await page.getByTestId('view3d-section-off').check();
  await page.getByTestId('view3d-section').click();
  await page.getByTestId('view3d-view-iso').click();
  await page.getByTestId('view3d-mechanical').click();
  await expect(page.getByTestId('mech-editor')).toBeVisible();

  // The lid 5 mm lower: the pin header and the board meet it.
  const z = page.getByTestId('mech-z');
  const lidZ = await z.inputValue();
  await z.fill(String(Number(lidZ) - 5));
  await z.press('Enter');
  await expect(summary).toContainText(/[1-9]\d* errors?\b/u, { timeout: 60_000 });
  await still();
  await shoot(page, 'enclosure-collision');
  await page.getByTestId('mech-finding').first().click();
  await still();
  await shoot(view, 'enclosure-finding');

  // The same findings in the layout editor's design rules check.
  await page.locator('[role="tab"]', { hasText: /^Blinky$/u }).click();
  await settle(page);
  await page.getByTestId('board-fill').click();
  await edited(page, /fill-zones|Fill/u);
  await page.getByTestId('board-drc').click();
  await expect(page.getByTestId('drc-summary')).toBeVisible();
  await expect(page.getByTestId('drc-panel')).toContainText('collides with Enclosure lid', {
    timeout: 60_000,
  });
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('drc-panel'), 'enclosure-drc');
  await page.getByTestId('board-drc').click();
  await page.locator('[role="tab"]', { hasText: 'Blinky (3D)' }).click();
  await expect(canvas).toBeVisible({ timeout: 60_000 });
  await page.getByTestId('mech-body').nth(1).click();
  await page.getByTestId('mech-z').fill(lidZ);
  await page.getByTestId('mech-z').press('Enter');
  await expect(summary).toContainText('No collisions', { timeout: 60_000 });

  // The bottom shell 0.3 mm off: holes beside their bosses, a tight wall.
  await page.getByTestId('mech-body').nth(0).click();
  const x = page.getByTestId('mech-x');
  const bottomX = await x.inputValue();
  await x.fill(String(Number(bottomX) + 0.3));
  await x.press('Enter');
  await expect(
    page.locator('[data-testid="mech-finding"][data-code="mechanical-mounting"]').first(),
  ).toBeVisible({ timeout: 60_000 });
  // Without a body selected, the findings are in view.
  await page.getByTestId('mech-body').nth(0).click();
  await expect(page.getByTestId('mech-editor')).toHaveCount(0);
  await page.mouse.move(5, 300);
  await shoot(panel, 'enclosure-mounting');
  await page.getByTestId('mech-body').nth(0).click();
  await page.getByTestId('mech-x').fill(bottomX);
  await page.getByTestId('mech-x').press('Enter');
  await expect(summary).toContainText('No collisions', { timeout: 60_000 });

  // Height areas from the enclosure, shown in the layout editor.
  await page.getByTestId('mech-areas').click();
  await expect(page.getByTestId('view3d-message')).toContainText('height levels added', {
    timeout: 60_000,
  });
  await page.getByTestId('view3d-export').click();
  await shoot(page.locator('.workspace__main'), 'enclosure-export');
  await page.getByTestId('view3d-export').click();
  await page.locator('[role="tab"]', { hasText: /^Blinky$/u }).click();
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(viewerCanvas(page), 'enclosure-areas');

  // The minimum clearance in the design rules.
  await page.getByTestId('board-rules').click();
  await page.getByTestId('rules-tab-constraints').click();
  await shoot(page.getByTestId('rules-dialog'), 'enclosure-rule');
  await page.keyboard.press('Escape');
  await close();
});

// --- Systems of several boards (M18) -----------------------------------------

test('systems', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const project = join(PROJECTS, 'Station');
  const ewerk = (...args: string[]): string =>
    execFileSync(ewerkBinary(), args, {
      env: { ...process.env, EW_LIBRARY_DIR: join(PROJECTS, '..', 'no-library') },
      encoding: 'utf8',
    });
  ewerk('synth', 'system', project);

  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await queueDialogAnswer(app, join(project, 'Station.ewproj'));
  await page.getByTestId('open-project').click();
  await page.getByTestId('workspace').waitFor();
  const system = page.locator('[data-testid^="tree-doc:"]').filter({ hasText: /^Station$/u });
  await system.click();
  await page.mouse.move(10, 10);
  await shoot(page.getByTestId('details-system'), 'system-details');
  await system.dblclick();
  const editor = page.getByTestId('system-editor');
  await expect(editor).toBeVisible();
  await expect(page.getByTestId('system-summary')).toContainText('2 errors', { timeout: 60_000 });
  await page.mouse.move(10, 10);
  await shoot(page, 'system-boards');

  // Adding a board.
  await page.getByTestId('system-add-board').click();
  await shoot(editor, 'system-add-board');
  await page.getByTestId('system-add-board').click();

  // The stacking header with its pins.
  await page.getByTestId('system-tab-connections').click();
  await expect(page.getByTestId('system-link-pins').locator('tbody tr')).toHaveCount(16);
  await shoot(editor, 'system-connections');

  // The cable.
  await page.getByTestId('system-tab-cables').click();
  await expect(page.getByTestId('system-wire')).toHaveCount(4);
  await shoot(editor, 'system-cables');

  // The findings.
  await page.getByTestId('system-tab-check').click();
  await expect(page.getByTestId('system-finding')).toHaveCount(3);
  await shoot(editor, 'system-check');

  // The system in 3D, with the models of a KiCad installation.
  await page.getByTestId('system-tab-view3d').click();
  const canvas = page.locator('[data-testid="view3d-canvas"][data-ready="true"]');
  await expect(canvas).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId('view3d-models')).toHaveText(/^(\d+) of \1 models$/u, {
    timeout: 120_000,
  });
  await page.mouse.move(5, 300);
  await page.waitForTimeout(800);
  await shoot(editor, 'system-3d');

  // A collision: the shield 7 mm lower meets the carrier's controller.
  await page.getByTestId('system-tab-boards').click();
  const shield = page.getByTestId('system-board').filter({ has: page.locator('[value="Shield"]') });
  await shield.getByTestId('system-board-z').fill('3');
  await shield.getByTestId('system-board-z').press('Enter');
  await page.getByTestId('system-tab-check').click();
  await expect(
    page.locator('[data-testid="system-finding"][data-code="system-collision"]').first(),
  ).toBeVisible({ timeout: 60_000 });
  await shoot(editor, 'system-collision');
  await page.getByTestId('toolbar-undo').click();

  // The outputs, and the harness drawing.
  await page.getByTestId('system-outputs').click();
  await expect(page.getByTestId('system-message')).toContainText('files written', {
    timeout: 60_000,
  });
  await shootSvg(page, join(project, 'outputs/station/station-w1-harness.svg'), 'system-harness');
  await close();
});

// --- The part catalog (M19), with the installed base library --------------

test('part catalog', async () => {
  test.setTimeout(300_000);
  // The real base library of this machine (KiCad's libraries, CC BY-SA),
  // copied so the app's own data stay untouched (without the 3D meshes).
  const installed = join(homedir(), 'Library/Application Support/ElectronicWerk/library');
  test.skip(!existsSync(join(installed, 'library.sqlite')), 'needs an installed base library');
  const data = mkdtempSync(join(tmpdir(), 'ew-docs-catalog-'));
  writeFileSync(join(data, 'settings.json'), JSON.stringify({ language: 'en', theme: 'light' }));
  mkdirSync(join(data, 'library'));
  for (const file of ['library.sqlite', 'LICENSE.md', 'decisions.json']) {
    if (existsSync(join(installed, file))) {
      cpSync(join(installed, file), join(data, 'library', file));
    }
  }
  const { page, close } = await start({ userDataDir: data });
  await page.setViewportSize({ width: 1400, height: 860 });
  await page.getByTestId('library').click();
  await expect(page.getByTestId('library-manager')).toHaveAttribute('data-installed', 'true');
  await expect(page.getByTestId('library-kind-part')).toHaveAttribute('aria-selected', 'true');

  // A basic part: a resistor with a choice of packages.
  await page.getByTestId('library-category-passive').click();
  await page.getByTestId('library-category-passive/resistor').click();
  await page.locator('.library-row[data-name="Device:R"]').click();
  await expect(page.getByTestId('part-footprint')).toHaveAttribute('data-state', 'ready');
  await page.mouse.move(10, 840);
  await page.waitForTimeout(400);
  await shoot(page, 'part-catalog');
  await shoot(page.getByTestId('library-categories'), 'part-categories');
  // A favourite: the star, and the list above the categories.
  await page.getByTestId('part-favorite').click();
  await page.getByTestId('library-category-@favorites').click();
  await expect(page.locator('.library-row[data-name="Device:R"]')).toBeVisible();
  await page.locator('.library-row[data-name="Device:R"]').click();
  await page.mouse.move(10, 840);
  await page.waitForTimeout(400);
  await shoot(page, 'part-catalog-favorites');

  // Parameters: LDOs with a 3.3 V output for 0.5 to 2 A.
  await page.getByTestId('library-category-*').click();
  await page.getByTestId('library-search').fill('LDO');
  await page.getByTestId('library-params').locator('summary').click();
  await page.getByTestId('library-param-voltageMin').fill('3.3');
  await page.getByTestId('library-param-voltageMax').fill('3.3');
  await page.getByTestId('library-param-currentMin').fill('500m');
  await page.getByTestId('library-param-currentMax').fill('2');
  await expect(page.locator('.library-row').first()).toBeVisible();
  await page.locator('.library-row').first().click();
  await page.mouse.move(10, 840);
  await page.waitForTimeout(400);
  await shoot(page, 'part-catalog-params');
  await page.getByTestId('library-params-clear').click();

  // A complete part: a microcontroller with its own package.
  await page.getByTestId('library-category-ic').click();
  await page.getByTestId('library-category-ic/mcu').click();
  await page.getByTestId('library-category-ic/mcu/ST').click();
  await page.getByTestId('library-search').fill('STM32F401RE');
  await expect(page.getByTestId('library-count')).toContainText('1 result');
  await page.locator('.library-row[data-name="MCU_ST_STM32F4:STM32F401RETx"]').click();
  await expect(page.getByTestId('part-details')).toHaveAttribute('data-name', 'STM32F401RETx');
  await expect(page.getByTestId('part-package-fixed')).toBeVisible();
  await expect(page.getByTestId('part-footprint')).toHaveAttribute('data-state', 'ready');
  await page.mouse.move(10, 840);
  await page.waitForTimeout(400);
  await shoot(page, 'part-catalog-mcu');
  await close();
});

test('online parts', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const { app, page, close } = await start({
    settings: { theme: 'light' },
    libraryFeed: demoLibraryRelease(),
  });
  await page.setViewportSize({ width: 1400, height: 860 });
  // A base library, so the import finds a duplicate.
  await page.getByTestId('library').click();
  await page.getByTestId('library-download').click();
  await expect(page.getByTestId('library-manager')).toHaveAttribute('data-installed', 'true');
  await page.getByTestId('library-close').click();
  await createProjectWithWizard(page, 'Timer', 'empty');

  // The online part libraries.
  await page.keyboard.press('ControlOrMeta+Shift+P');
  await page.getByTestId('command-input').fill('parts online');
  await page.keyboard.press('Enter');
  await page.getByTestId('online-query').fill('NE555');
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('online-parts'), 'parts-online');

  // A SnapEDA download: the footprint is in the base library already.
  const parts = resolve(import.meta.dirname, '../../../../crates/ew-core/tests/fixtures/parts');
  const downloads = '/tmp/ElectronicWerk/Downloads';
  rmSync(downloads, { recursive: true, force: true });
  mkdirSync(downloads, { recursive: true });
  cpSync(join(parts, 'NE555-DEMO.zip'), join(downloads, 'NE555-DEMO.zip'));
  cpSync(join(parts, 'ul_OPAMP-DEMO.zip'), join(downloads, 'ul_OPAMP-DEMO.zip'));
  await queueDialogAnswer(app, join(downloads, 'NE555-DEMO.zip'));
  await page.getByTestId('online-import-file').click();
  const importer = page.getByTestId('download-import');
  await expect(importer.getByTestId('duplicate-exact')).toBeVisible();
  await shoot(importer, 'parts-import');
  await page.getByTestId('download-import-start').click();
  await expect(importer).toBeHidden();

  // An Ultra Librarian download with its own footprint and 3D model.
  await page.keyboard.press('ControlOrMeta+Shift+P');
  await page.getByTestId('command-input').fill('parts online');
  await page.keyboard.press('Enter');
  await queueDialogAnswer(app, join(downloads, 'ul_OPAMP-DEMO.zip'));
  await page.getByTestId('online-import-file').click();
  await expect(importer.getByTestId('import-model')).toBeVisible();
  await shoot(importer, 'parts-import-ul');
  await page.getByTestId('download-import-start').click();
  await expect(importer).toBeHidden();
  await expect(page.getByTestId('notice').last()).toContainText('Imported');
  await shoot(page.getByTestId('notices'), 'parts-imported');

  // The accounts in the settings.
  await page.getByTestId('open-settings').click();
  await shoot(page.getByTestId('settings-providers'), 'parts-settings');
  await close();
});

// --- GitHub (M11) -------------------------------------------------------------

/** Closes the notices (they would cover the panels). */
async function clearNotices(page: Page): Promise<void> {
  const close = page.locator('.toast__close');
  while ((await close.count()) > 0) {
    await close.first().click();
  }
}

/** A repository with one commit (for the "Open from GitHub" list). */
function sampleRepo(github: FakeGithub, name: string, description: string, secret: boolean): void {
  const dir = join(PROJECTS, '..', 'Sources', name);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'README.md'), `# ${name}\n`);
  const git = (...args: string[]): void => {
    execFileSync('git', args, { cwd: dir });
  };
  git('init', '--initial-branch=main');
  git('add', '.');
  git('-c', 'user.name=Octo Maker', '-c', 'user.email=octo@example.com', 'commit', '-m', 'Start');
  github.addRepo({ owner: 'octo-maker', name, private: secret, description }, dir);
}

test('github', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const github = await startFakeGithub();
  try {
    const { page, close } = await start({
      settings: { theme: 'light' },
      env: {
        EW_ENABLE_GITHUB: '1',
        EW_GITHUB_API: github.api,
        EW_GITHUB_WEB: github.url,
        EW_GITHUB_CLIENT_ID: 'Iv1.docs-client',
        EW_GITHUB_APP_SLUG: 'electronicwerk',
      },
    });
    await page.setViewportSize({ width: 1400, height: 900 });

    // Sign in with the device flow.
    await page.getByTestId('open-settings').click();
    await page.getByTestId('github-sign-in-open').click();
    await page.getByTestId('github-device-start').click();
    await expect(page.getByTestId('github-device-code')).toBeVisible();
    await page.mouse.move(5, 5);
    await shoot(page.getByTestId('github-sign-in'), 'github-sign-in');
    github.approveDevice();
    await expect(page.getByTestId('github-sign-in')).toBeHidden();
    await expect(page.getByTestId('github-account')).toContainText('octo-maker');
    await expect(page.getByTestId('github-method')).toBeVisible();
    await shoot(page.getByTestId('settings-github'), 'github-settings');
    await page.keyboard.press('Escape');

    // A new project on GitHub, in an empty repository made for it on GitHub
    // and chosen for the app.
    github.addRepo({
      owner: 'octo-maker',
      name: 'Bench-Supply',
      private: true,
      description: 'Adjustable 0–30 V bench supply',
    });
    github.installApp('all');
    await page.getByTestId('new-project').click();
    await page.getByTestId('wizard-name').fill('Bench Supply');
    await page.getByTestId('wizard-storage-github').click();
    await page.getByTestId('repo-target-select').selectOption('octo-maker/Bench-Supply');
    await page.mouse.move(5, 5);
    await shoot(page.getByTestId('wizard'), 'wizard-github');
    await page.getByTestId('wizard-next').click();
    await page.getByTestId('template-demo').click();
    await page.getByTestId('wizard-create').click();
    await expect(page.getByText('The project is on GitHub: octo-maker/Bench-Supply')).toBeVisible();

    // Work, save, commit.
    await page.getByTestId('tree-project').click();
    const revision = page.getByTestId('project-revision');
    await revision.fill('B');
    await revision.press('Enter');
    await page.getByTestId('toolbar-save').click();
    await expect(page.getByTestId('dirty-indicator')).toHaveAttribute('data-dirty', 'false');
    const folder = join(PROJECTS, 'Bench Supply');
    writeFileSync(join(folder, 'NOTES.md'), '# Notes\n\nOrder 10 boards after the review.\n');
    // Coming back to the window reads the git state again.
    await page.evaluate(() => window.dispatchEvent(new Event('focus')));
    await page.getByTestId('toolbar-git').click();
    await expect(page.getByTestId('toolbar-git-count')).toHaveText('2');
    await page.getByTestId('git-message').fill('Revision B: notes for the order');
    await clearNotices(page);
    await page.mouse.move(5, 5);
    await shoot(page, 'github-source-control');
    await shoot(page.getByTestId('toolbar-git'), 'github-toolbar');
    await page.getByTestId('git-commit-push').click();
    await expect(page.getByTestId('git-no-changes')).toBeVisible();
    // The push must be done before someone else clones.
    await expect(page.getByTestId('git-sync')).toHaveText('Up to date with GitHub');

    // Someone else changes the same file on GitHub: a conflict.
    const other = join(PROJECTS, '..', 'Other');
    rmSync(other, { recursive: true, force: true });
    mkdirSync(other, { recursive: true });
    const authed = `${github.url.replace('http://', `http://x-access-token:${github.token}@`)}/octo-maker/Bench-Supply.git`;
    const run = (cwd: string, ...args: string[]): Promise<void> =>
      new Promise((done, fail) => {
        const env = { ...process.env, GIT_TERMINAL_PROMPT: '0' };
        execFile('git', ['-c', 'credential.helper=', ...args], { cwd, env }, (error) => {
          if (error === null) {
            done();
          } else {
            fail(new Error(error.message));
          }
        });
      });
    await run(other, 'clone', authed, 'copy');
    writeFileSync(join(other, 'copy', 'NOTES.md'), '# Notes\n\nOrder 25 boards.\n');
    await run(
      join(other, 'copy'),
      '-c',
      'user.name=Ada',
      '-c',
      'user.email=ada@example.com',
      'commit',
      '-am',
      'More boards',
    );
    await run(join(other, 'copy'), 'push', 'origin', 'main');
    writeFileSync(join(folder, 'NOTES.md'), '# Notes\n\nOrder 12 boards after the review.\n');
    await page.evaluate(() => window.dispatchEvent(new Event('focus')));
    await page.getByTestId('git-message').fill('Two more boards');
    await page.getByTestId('git-commit').click();
    await page.getByTestId('git-fetch').click();
    await expect(page.getByTestId('git-sync')).toContainText('Commits to pull: 1');
    await page.getByTestId('git-pull').click();
    await expect(page.getByTestId('git-problem')).toBeVisible();
    await clearNotices(page);
    await page.mouse.move(5, 5);
    await shoot(page.getByTestId('source-control'), 'github-conflict');

    // A new branch.
    await page.getByTestId('git-branch').selectOption('::new');
    await page.getByTestId('git-new-branch-name').fill('rev-c');
    await shoot(page.getByTestId('git-new-branch'), 'github-new-branch');
    await page.getByTestId('toolbar-close').click();

    // Open from GitHub.
    sampleRepo(github, 'led-matrix', '8×8 LED matrix with a shift register driver', false);
    sampleRepo(github, 'sensor-node', 'Battery powered sensor node', true);
    await page.getByTestId('open-github').click();
    await page.locator('[data-repo="octo-maker/Bench-Supply"]').click();
    await page.mouse.move(5, 5);
    await shoot(page.getByTestId('github-clone'), 'github-clone');
    await page.keyboard.press('Escape');
    await close();
    rmSync(other, { recursive: true, force: true });
    rmSync(join(PROJECTS, '..', 'Sources'), { recursive: true, force: true });
  } finally {
    await github.close();
  }
});

// --- Scripts and AI agents (M12) ---------------------------------------------

/** The newest `ewerk` binary built by cargo. */
function ewerkBinary(): string {
  const target = resolve(import.meta.dirname, '../../../../target');
  const name = process.platform === 'win32' ? 'ewerk.exe' : 'ewerk';
  const found = ['release', 'debug']
    .map((profile) => join(target, profile, name))
    .filter((path) => existsSync(path))
    .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
  if (found === undefined) {
    throw new Error('build the command-line tool first: cargo build -p ew-cli');
  }
  return found;
}

test('automation', async () => {
  test.setTimeout(240_000);
  freshProjects();
  // The cookbook's status LED, built with the command-line tool.
  const project = join(PROJECTS, 'Status LED');
  const ewerk = (...args: string[]): void => {
    execFileSync(ewerkBinary(), args, {
      env: { ...process.env, EW_LIBRARY_DIR: join(PROJECTS, '..', 'no-library') },
    });
  };
  ewerk('project', 'new', project, '--width', '30', '--height', '20');
  ewerk(
    'script',
    resolve(import.meta.dirname, '../../../../examples/automation/status-led.jsonl'),
    '--project',
    project,
  );

  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await page.getByTestId('open-settings').click();
  await shoot(page.getByTestId('settings-automation'), 'automation-settings');
  await page.keyboard.press('Escape');

  await queueDialogAnswer(app, join(project, 'Status LED.ewproj'));
  await page.getByTestId('open-project').click();
  await page.getByTestId('workspace').waitFor();
  const sheet = await openDocument(page, 'Root');
  // The three parts, in the middle of the view.
  const parts: Point = [55_880_000, 180_340_000];
  await zoomAt(page, parts, 6);
  const [x, y] = await toScreen(sheet, parts);
  const box = await sheet.boundingBox();
  await page.mouse.move(x, y);
  await page.mouse.down({ button: 'middle' });
  await page.mouse.move(
    (box?.x ?? 0) + (box?.width ?? 0) / 2,
    (box?.y ?? 0) + (box?.height ?? 0) / 2,
    {
      steps: 5,
    },
  );
  await page.mouse.up({ button: 'middle' });
  await settle(page);
  await page.mouse.move(5, 5);
  await shoot(sheet, 'automation-schematic');
  const board = await openDocument(page, 'Status LED');
  await page.mouse.move(5, 5);
  await shoot(board, 'automation-board');

  // A plugin: the example of the documentation.
  await page.getByTestId('open-settings').click();
  const plugins = page.getByTestId('plugin-settings');
  await plugins.locator('summary').click();
  await queueDialogAnswer(
    app,
    resolve(import.meta.dirname, '../../../../examples/plugins/part-tools'),
  );
  await page.getByTestId('plugin-install').click();
  await expect(page.getByTestId('plugin-offer')).toBeVisible();
  await shoot(plugins, 'plugins-install');
  await page.getByTestId('plugin-install-confirm').click();
  await expect(page.getByTestId('plugin-part-tools')).toBeVisible();
  await page.mouse.move(5, 5);
  await shoot(plugins, 'plugins-settings');
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+Shift+P');
  await page.getByTestId('command-input').fill('part tools');
  await expect(page.getByTestId('command-palette').getByRole('option')).toHaveCount(3);
  await shoot(page.getByTestId('command-palette'), 'plugins-palette');
  await page.getByTestId('command-input').fill('summary of the parts');
  await page.keyboard.press('Enter');
  const notice = page.locator('.toast').filter({ hasText: 'Part tools:' });
  await expect(notice).toBeVisible();
  await shoot(notice, 'plugins-notice');
  await close();
});

// --- Assembly assistant (M13) -------------------------------------------------

test('assembly', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await createDemo(page, 'Sensor Board');
  await page.getByTestId('toolbar-close').click();
  // Two capacitors go to the bottom side (with the command-line tool).
  const project = join(PROJECTS, 'Sensor Board');
  const ewerk = (...args: string[]): string =>
    execFileSync(ewerkBinary(), args, {
      env: { ...process.env, EW_LIBRARY_DIR: join(PROJECTS, '..', 'no-library') },
      encoding: 'utf8',
    });
  const board = JSON.parse(ewerk('board', 'info', project, '--json')) as {
    footprints: { designator: string; at: [number, number] }[];
  };
  for (const designator of ['C1', 'C2']) {
    const fp = board.footprints.find((entry) => entry.designator === designator);
    if (fp !== undefined) {
      ewerk(
        'board',
        'place',
        project,
        designator,
        '--at',
        `${String(fp.at[0])},${String(fp.at[1])}`,
        '--side',
        'bottom',
      );
    }
  }
  await queueDialogAnswer(app, join(project, 'Sensor Board.ewproj'));
  await page.getByTestId('open-project').click();
  await page.getByTestId('workspace').waitFor();
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Sensor Board' }).first().click();
  await shoot(page.getByTestId('details-open-assembly'), 'assembly-button');
  await page.getByTestId('details-open-assembly').click();
  await expect(page.getByTestId('assembly-canvas')).toHaveAttribute('data-ready', 'true', {
    timeout: 30_000,
  });
  // Two groups done, one part of the third.
  for (let i = 0; i < 2; i += 1) {
    const before = await page.getByTestId('assembly-progress').textContent();
    await page.getByTestId('assembly-place').click();
    await expect(page.getByTestId('assembly-progress')).not.toHaveText(before ?? '');
  }
  await page.getByTestId('assembly-part').first().click();
  await expect(page.getByTestId('assembly-part').first()).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(400);
  await page.mouse.move(5, 5);
  await shoot(page, 'assembly');
  await shoot(page.getByTestId('assembly-current'), 'assembly-current');

  // The bottom side: seen from below.
  await page.getByTestId('assembly-first-side').selectOption('bottom');
  await expect(page.getByTestId('assembly-from-bottom')).toBeVisible();
  await page.waitForTimeout(400);
  await shoot(page.getByTestId('assembly'), 'assembly-bottom');
  await page.getByTestId('assembly-first-side').selectOption('top');

  // The workbench window.
  const opened = app.waitForEvent('window');
  await page.getByTestId('assembly-detach').click();
  const second = await opened;
  await second.setViewportSize({ width: 1600, height: 900 });
  await expect(second.getByTestId('assembly-canvas')).toHaveAttribute('data-ready', 'true', {
    timeout: 30_000,
  });
  await second.waitForTimeout(400);
  await second.mouse.move(5, 5);
  await shoot(second, 'assembly-workbench');
  await close();
});

test('version comparison', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 860 });
  await createDemo(page, 'Sensor Board');
  await page.getByTestId('toolbar-close').click();
  // Two commits: the demo, then a part moved and the last connections
  // routed (with the command-line tool).
  const project = join(PROJECTS, 'Sensor Board');
  const first = await commitAll(project, 'First layout');
  const ewerk = (...args: string[]): string =>
    execFileSync(ewerkBinary(), args, {
      env: { ...process.env, EW_LIBRARY_DIR: join(PROJECTS, '..', 'no-library') },
      encoding: 'utf8',
    });
  ewerk('board', 'place', project, 'C3', '--at', '31.1111,31');
  ewerk('board', 'route', project);
  await commitAll(project, 'C3 moved, last connections routed');
  await queueDialogAnswer(app, join(project, 'Sensor Board.ewproj'));
  await page.getByTestId('open-project').click();
  await page.getByTestId('workspace').waitFor();
  await page.locator('[data-testid^="tree-doc:"]', { hasText: 'Sensor Board' }).first().click();
  await shoot(page.getByTestId('details-compare'), 'compare-button');
  await page.getByTestId('details-compare').click();
  await expect(page.getByTestId('compare-canvas')).toHaveAttribute('data-ready', 'true', {
    timeout: 30_000,
  });
  await page.getByTestId('compare-base').selectOption(`rev:${first}`);
  await expect(page.getByTestId('compare-summary')).toContainText('1 changed');
  await page.getByTestId('compare-entry').filter({ hasText: 'C3' }).click();
  await page.waitForTimeout(400);
  await page.mouse.move(5, 5);
  await shoot(page, 'compare-board');
  await shoot(page.locator('.compare-view__panel'), 'compare-panel');
  await close();
});

test('documentation and statistics', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 900 });
  await createDemo(page, 'Sensor Board');

  // The design statistics in the project details.
  await page.getByTestId('tree-project').click();
  const stats = page.getByTestId('design-statistics');
  await expect(stats.getByTestId('statistics-board')).toBeVisible();
  await stats.scrollIntoViewIfNeeded();
  await shoot(stats, 'statistics');

  // A documentation output in the output job.
  await page.getByTestId('toolbar-outputs').click();
  await page.getByTestId('outputs-add').selectOption('documentation');
  await expect(page.getByTestId('output-documentation-schematic')).toBeVisible();
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('output-job'), 'documentation-output');
  await page.getByTestId('output-generate-one').click();
  const file = join(
    PROJECTS,
    'Sensor Board',
    'outputs',
    'generated',
    'documentation',
    'Sensor_Board-documentation.html',
  );
  await expect.poll(() => existsSync(file), { timeout: 60_000 }).toBe(true);

  // The documentation itself, in a browser window.
  const opened = app.waitForEvent('window');
  await app.evaluate(async ({ BrowserWindow }, path) => {
    const window = new BrowserWindow({ width: 1100, height: 900, show: true });
    await window.loadFile(path);
  }, file);
  const doc = await opened;
  await doc.setViewportSize({ width: 1100, height: 900 });
  await doc.waitForLoadState('load');
  await shoot(doc, 'documentation-top');
  await doc.locator('#board').scrollIntoViewIfNeeded();
  await doc.evaluate(() => {
    window.scrollBy(0, -20);
  });
  await shoot(doc, 'documentation-board');
  await doc.locator('#statistics').scrollIntoViewIfNeeded();
  await shoot(doc, 'documentation-statistics');
  await close();
});

test('panel', async () => {
  test.setTimeout(240_000);
  freshProjects();
  const { page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 1440 });
  await createDemo(page, 'Sensor Board');

  // The panel settings with the default panel: 2 × 2 with mouse bites.
  await page.getByTestId('toolbar-outputs').click();
  await page.getByTestId('outputs-panel').getByRole('button').click();
  await page.getByTestId('panel-enabled').check();
  await expect(page.getByTestId('panel-image')).toBeVisible();
  await page.mouse.move(5, 5);
  await page.waitForTimeout(300);
  await shoot(page.getByTestId('output-job'), 'panel-settings');
  await shoot(page.getByTestId('panel-preview'), 'panel-preview-mouse-bites');

  // V-score without rails: the hints say what is left out.
  await page.getByTestId('panel-separation-vScore').click();
  await page.getByTestId('panel-rails').selectOption('none');
  await expect(page.getByTestId('panel-warning')).toHaveCount(2);
  await page.waitForTimeout(300);
  await shoot(page.getByTestId('panel-preview'), 'panel-preview-v-score');
  await page.getByTestId('panel-rails').selectOption('topBottom');
  await page.getByTestId('panel-separation-mouseBites').click();
  await expect(page.getByTestId('panel-warning')).toHaveCount(0);

  // The panel Gerbers in the Gerber viewer.
  await page.setViewportSize({ width: 1400, height: 900 });
  await page.getByTestId('toolbar-save').click();
  await page.getByTestId('outputs-generate').click();
  await expect(
    page.getByTestId('outputs-list').locator('[data-status="done"]').first(),
  ).toBeVisible({ timeout: 90_000 });
  await expect(page.getByTestId('outputs-generate')).toBeEnabled({ timeout: 90_000 });
  // No messages over the picture.
  const toasts = page.locator('.toast');
  await expect(toasts.filter({ hasText: 'Generated' })).toHaveCount(1);
  while ((await toasts.count()) > 0) {
    await toasts.first().locator('.toast__close').click();
  }
  await page.getByTestId('outputs-gerber-viewer').click();
  await expect(page.getByTestId('gerber-canvas')).toHaveAttribute('data-ready', 'true', {
    timeout: 30_000,
  });
  await page.waitForTimeout(500);
  await page.mouse.move(10, 10);
  await shoot(page, 'panel-gerber');
  await close();
});

// --- Interoperability (M14) ---------------------------------------------------

const EAGLE_FIXTURE = resolve(
  import.meta.dirname,
  '../../../../crates/ew-eagle/tests/fixtures/blinky',
);

/** Closes every notice (they would cover the pictures). */
async function closeToasts(page: Page): Promise<void> {
  const toasts = page.locator('.toast');
  while ((await toasts.count()) > 0) {
    await toasts.first().locator('.toast__close').click();
  }
}

test('interoperability', async () => {
  test.setTimeout(300_000);
  freshProjects();
  const eagle = '/tmp/ElectronicWerk/Eagle/blinky';
  rmSync(eagle, { recursive: true, force: true });
  cpSync(EAGLE_FIXTURE, eagle, { recursive: true });
  const { app, page, close } = await start({ settings: { theme: 'light' } });
  await page.setViewportSize({ width: 1400, height: 900 });

  // An Eagle project: the dialog and the report.
  await queueDialogAnswer(app, join(eagle, 'blinky.sch'));
  await page.getByTestId('import-eagle').click();
  await page.getByTestId('kicad-import-name').fill('Eagle Blinky');
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('kicad-import-dialog'), 'import-eagle-dialog');
  await page.getByTestId('kicad-import-start').click();
  const report = page.getByTestId('import-report');
  await expect(report).toBeVisible();
  await shoot(report, 'import-eagle-report');
  await report.getByRole('button', { name: 'Close', exact: true }).last().click();

  // The timer sheet and the board.
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Timer$/u })
    .dblclick();
  await settle(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'import-eagle-sheet');
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Eagle Blinky$/u })
    .filter({ hasNotText: 'Timer' })
    .last()
    .dblclick();
  await settle(page);
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  await page.getByTestId('board-fill').click();
  await page.waitForTimeout(500);
  await closeToasts(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'import-eagle-board');

  // The external autorouter.
  const folder = join(PROJECTS, 'Eagle Blinky');
  await queueDialogAnswer(app, join(folder, 'Eagle_Blinky.dsn'));
  await page.getByTestId('board-autorouter').click();
  await page.getByTestId('autorouter-tab-external').click();
  await page.getByTestId('autorouter-export').click();
  await expect(page.getByTestId('autorouter-saved')).toBeVisible();
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('autorouter-dialog'), 'autorouter-dialog');
  await page.getByTestId('autorouter-close').click();

  // A DXF drawing in the output job, then the Gerbers for the reference.
  await page.getByTestId('toolbar-outputs').click();
  await page.getByTestId('outputs-add').selectOption('dxf');
  await expect(page.getByTestId('output-dxf-default-layers')).toBeChecked();
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('output-job'), 'output-dxf');
  // An ODB++ product model of the same board.
  await page.getByTestId('outputs-add').selectOption('odb');
  await expect(page.getByTestId('output-odb-compression')).toHaveValue('tgz');
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('output-job'), 'output-odb');
  await page.getByTestId('toolbar-save').click();
  await page.getByTestId('outputs-generate').click();
  await expect(page.getByTestId('outputs-generate')).toBeEnabled({ timeout: 90_000 });
  await expect(
    page.getByTestId('outputs-list').locator('[data-status="done"]').first(),
  ).toBeVisible({ timeout: 90_000 });
  await closeToasts(page);
  const gerbers = join(folder, 'outputs', 'generated', 'gerber');
  const files = readdirSync(gerbers);
  const copper = files.find((f) => f.includes('Copper_Top')) ?? '';
  const drill = files.find((f) => f.endsWith('.drl')) ?? '';

  // Gerber files as a reference drawing on the board.
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Eagle Blinky$/u })
    .last()
    .dblclick();
  await settle(page);
  await queueDialogAnswer(app, `${join(gerbers, copper)}\n${join(gerbers, drill)}`);
  await boardTool(page, 'board-gerber-ref');
  await page.getByTestId('gerber-ref-choose').click();
  await expect(page.getByTestId('gerber-ref-files').locator('tbody tr')).toHaveCount(2);
  // The board's own files lie where the board is: keep their coordinates.
  await page.getByTestId('gerber-ref-origin').uncheck();
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('gerber-ref-dialog'), 'gerber-reference-dialog');
  await page.getByTestId('gerber-ref-import').click();
  await expect(page.getByTestId('gerber-ref-dialog')).toBeHidden();
  await page.waitForTimeout(500);
  await closeToasts(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'gerber-reference-board');

  // The whole project as a KiCad project.
  await queueDialogAnswer(app, join(PROJECTS, 'Eagle Blinky KiCad'));
  await page.getByTestId('open-palette').click();
  await page.getByTestId('command-input').fill('export as a kicad');
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('command-palette'), 'export-kicad-command');
  await page.keyboard.press('Enter');
  await expect(page.getByText(/KiCad project written/u)).toBeVisible();
  await shoot(page.locator('.toast').first(), 'export-kicad-notice');
  await closeToasts(page);

  // The board's Gerber, drill and IPC-D-356 files as a new, editable board.
  await page.getByTestId('toolbar-close').click();
  await page.getByTestId('close-dont-save').click();
  await expect(page.getByTestId('import-gerber')).toBeVisible();
  const netlists = join(folder, 'outputs', 'generated', 'netlists');
  const made = [
    ...readdirSync(gerbers).map((file) => join(gerbers, file)),
    ...readdirSync(netlists)
      .filter((file) => file.endsWith('.d356'))
      .map((file) => join(netlists, file)),
  ];
  await queueDialogAnswer(app, made.join('\n'));
  await page.getByTestId('import-gerber').click();
  await expect(page.getByTestId('gerber-import-dialog')).toBeVisible();
  await page.getByTestId('gerber-import-name').fill('Blinky from Gerber');
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('gerber-import-dialog'), 'gerber-import-dialog');
  await page.getByTestId('gerber-import-start').click();
  await expect(page.getByTestId('gerber-report')).toBeVisible({ timeout: 60_000 });
  await page.mouse.move(5, 5);
  await shoot(page.getByTestId('gerber-report'), 'gerber-import-report');
  await page.getByTestId('gerber-report-close').click();
  await page
    .locator('[data-testid^="tree-doc:"]')
    .filter({ hasText: /^Blinky from Gerber$/u })
    .last()
    .dblclick();
  await settle(page);
  await page.waitForTimeout(500);
  await closeToasts(page);
  await page.mouse.move(10, 10);
  await shoot(page, 'gerber-import-board');
  await close();
});
