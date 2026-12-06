/**
 * The tutorial of the documentation: a first board from scratch (an LED
 * with its resistor on a pin header), from the new project to the Gerber
 * files. It takes the pictures of `docs/guide/tutorial.md`.
 *
 * `EW_DOCS_VIDEO=<folder>` records the same steps as screen videos instead
 * (`tutorial-schematic.webm`, `tutorial-board.webm`, `tutorial-outputs.webm`):
 * slower, with a visible pointer, the pressed keys and a caption for every
 * step.
 */
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

import { expect, test, type Locator, type Page } from '@playwright/test';

import { launchApp, type LaunchedApp } from '../fixtures';
import { openDocument, settle, viewerCanvas, type Point } from '../viewer-helpers';
import { Director, VIDEO_DIR, VIDEO_SIZE } from './director';

const PROJECTS = '/tmp/ElectronicWerk/Projects';
const OUT = resolve(import.meta.dirname, '../../../../docs/public/screenshots');
const MM = 1_000_000;

/** The base library of this machine (KiCad's libraries, CC BY-SA), copied. */
const INSTALLED = join(homedir(), 'Library/Application Support/ElectronicWerk/library');

function freshLibraryProfile(): string {
  const data = mkdtempSync(join(tmpdir(), 'ew-docs-tutorial-'));
  writeFileSync(join(data, 'settings.json'), JSON.stringify({ language: 'en', theme: 'light' }));
  mkdirSync(join(data, 'library'));
  for (const file of ['library.sqlite', 'LICENSE.md', 'decisions.json', 'meshes']) {
    if (existsSync(join(INSTALLED, file))) {
      cpSync(join(INSTALLED, file), join(data, 'library', file), { recursive: true });
    }
  }
  return data;
}

async function start(): Promise<LaunchedApp & { director: Director }> {
  rmSync(PROJECTS, { recursive: true, force: true });
  mkdirSync(PROJECTS, { recursive: true });
  const raw = join(tmpdir(), 'ew-docs-video-raw');
  const launched = await launchApp({
    projectsDir: PROJECTS,
    userDataDir: freshLibraryProfile(),
    // The 3D models of a local KiCad installation, if any.
    kicadModels: true,
    ...(VIDEO_DIR === '' ? {} : { recordVideo: { dir: raw, size: VIDEO_SIZE } }),
  });
  if (VIDEO_DIR !== '') {
    // The window itself gets the size of the video (the viewport alone
    // would leave a grey band in the recording).
    await launched.app.evaluate(({ BrowserWindow }, size) => {
      BrowserWindow.getAllWindows()[0]?.setContentSize(size.width, size.height);
    }, VIDEO_SIZE);
  }
  await launched.page.setViewportSize(VIDEO_SIZE);
  await expect(launched.page.getByTestId('engine-status')).toHaveAttribute('data-state', 'ready');
  const director = new Director(launched.page);
  await director.prepare();
  return { ...launched, director };
}

/** A picture for the tutorial (not while recording a video). */
async function shoot(director: Director, target: Page | Locator, name: string): Promise<void> {
  if (director.video) {
    return;
  }
  const page = 'page' in target ? target.page() : target;
  await page.mouse.move(5, 795);
  // Messages of earlier steps would cover the picture (their close
  // buttons may sit below a dialog's backdrop, so they are clicked here).
  await page.evaluate(() => {
    for (const button of document.querySelectorAll<HTMLButtonElement>('.toast__close')) {
      button.click();
    }
  });
  await page.waitForTimeout(250);
  await target.screenshot({
    path: join(OUT, `tutorial-${name}.png`),
    scale: 'css',
    animations: 'disabled',
  });
}

/** Saves and waits until the files are written. */
async function save(director: Director): Promise<void> {
  await director.click(director.page.getByTestId('toolbar-save'));
  await expect(director.page.getByTestId('toolbar-save')).toBeDisabled();
}

/** Places a part of the catalog with a package at a design point. */
async function placeFromCatalog(
  director: Director,
  options: {
    category: string[];
    name: string;
    search?: string;
    packageName: string;
    at: Point;
    turns?: number;
    value: string;
    shot?: string;
  },
): Promise<void> {
  const { page } = director;
  await director.click(page.getByTestId('toolbar-library'));
  const manager = page.getByTestId('library-manager');
  await expect(manager).toHaveAttribute('data-installed', 'true');
  await page.getByTestId('library-kind-part').click();
  // The catalog keeps the last search.
  await page.getByTestId('library-search').fill('');
  for (const category of options.category) {
    await director.click(page.getByTestId(`library-category-${category}`));
  }
  if (options.search !== undefined) {
    await director.fill(page.getByTestId('library-search'), options.search);
  }
  await director.click(page.locator(`.library-row[data-name="${options.name}"]`));
  await expect(page.getByTestId('part-footprint')).toHaveAttribute('data-state', 'ready');
  const select = page.getByTestId('part-package');
  const value = await select
    .locator('option', { hasText: options.packageName })
    .first()
    .getAttribute('value');
  await director.choose(select, value ?? '');
  await expect(page.getByTestId('part-footprint')).toHaveAttribute('data-state', 'ready');
  await director.pause(700);
  if (options.shot !== undefined) {
    await shoot(director, page, options.shot);
  }
  await director.click(page.getByTestId('part-place'));
  await expect(manager).toHaveCount(0);
  await director.hover(options.at);
  // The keys go to the drawing area.
  await viewerCanvas(page).focus();
  for (let i = 0; i < (options.turns ?? 0); i += 1) {
    await director.key('r');
  }
  await director.clickAt(options.at);
  await director.key('Escape', 'Esc');
  await director.fill(page.getByTestId('property-value'), options.value);
  await page.getByTestId('property-value').press('Enter');
  await director.pause(300);
}

interface BoardJson {
  footprints: {
    designator: string;
    at: Point;
    rotation?: number;
    pads: { number: string; at: Point }[];
  }[];
}

function readBoard(): BoardJson {
  return JSON.parse(
    readFileSync(join(PROJECTS, 'LED board', 'pcb', 'led-board.ewpcb'), 'utf8'),
  ) as BoardJson;
}

/** Where a pad of a part is on the board (nanometres). */
function padAt(board: BoardJson, designator: string, pad: string): Point {
  const fp = board.footprints.find((f) => f.designator === designator);
  const found = fp?.pads.find((p) => p.number === pad);
  if (fp === undefined || found === undefined) {
    throw new Error(`no pad ${designator}-${pad}`);
  }
  const angle = ((fp.rotation ?? 0) * Math.PI) / 180;
  const [x, y] = found.at;
  return [
    fp.at[0] + x * Math.cos(angle) - y * Math.sin(angle),
    fp.at[1] + x * Math.sin(angle) + y * Math.cos(angle),
  ];
}

/** Draws a wire through design points (millimetres). */
async function wire(director: Director, points: Point[], open = false): Promise<void> {
  await viewerCanvas(director.page).focus();
  await director.key('w');
  for (const [x, y] of points) {
    await director.clickAt([x * MM, y * MM]);
  }
  if (open) {
    // A wire that does not end on a pin ends with Enter.
    await director.key('Enter', '↵');
  }
  await director.key('Escape', 'Esc');
  await director.page.keyboard.press('Escape');
}

/** Places a power port at a design point (millimetres). */
async function power(director: Director, net: string, [x, y]: Point): Promise<void> {
  await viewerCanvas(director.page).focus();
  await director.key('p');
  await director.clickAt([x * MM, y * MM]);
  const input = director.page.getByTestId('editor-prompt-input');
  await director.fill(input, net);
  await input.press('Enter');
  await director.page.keyboard.press('Escape');
  await director.pause(300);
}

test('tutorial', async () => {
  test.setTimeout(900_000);
  test.skip(!existsSync(join(INSTALLED, 'library.sqlite')), 'needs an installed base library');
  const { page, close, director } = await start();
  const recording = (await page.video()?.path()) ?? '';

  // Part 1: the schematic.
  director.chapter('schematic');
  await director.caption('A new project with a small two-layer board');
  await director.click(page.getByTestId('new-project'));
  await director.fill(page.getByTestId('wizard-name'), 'LED board');
  await director.click(page.getByTestId('wizard-next'));
  await director.click(page.getByTestId('template-board-2l'));
  await director.click(page.getByTestId('wizard-next'));
  await director.fill(page.getByTestId('board-width'), '30');
  await director.fill(page.getByTestId('board-height'), '20');
  await shoot(director, page.getByTestId('wizard'), 'board-size');
  await director.click(page.getByTestId('wizard-create'));
  await page.getByTestId('workspace').waitFor();

  await director.caption('Open the schematic: double-click it in the project tree');
  const sheet = page.locator('[data-testid^="tree-doc:"]', { hasText: 'Root' }).first();
  const sheetBox = await sheet.boundingBox();
  await director.glide((sheetBox?.x ?? 0) + 40, (sheetBox?.y ?? 0) + 12);
  await openDocument(page, 'Root');
  await director.pause(800);
  await director.click(page.getByTestId('guide-close'));
  await director.zoom([97 * MM, 105 * MM], 5);

  await director.caption('Parts come from the catalog, together with their package');
  await placeFromCatalog(director, {
    category: ['connector'],
    search: 'Conn_01x02_Pin',
    name: 'Connector:Conn_01x02_Pin',
    packageName: 'PinHeader_1x02_P2.54mm_Vertical',
    at: [76.2 * MM, 106.68 * MM],
    value: 'Supply',
  });
  await director.caption('R turns a part before it is placed');
  await placeFromCatalog(director, {
    category: ['passive', 'passive/resistor'],
    name: 'Device:R',
    packageName: 'R_0805',
    at: [93.98 * MM, 106.68 * MM],
    turns: 1,
    value: '330',
    shot: 'catalog',
  });
  await placeFromCatalog(director, {
    category: ['discrete'],
    search: 'LED',
    name: 'Device:LED',
    packageName: 'LED_0805',
    at: [109.22 * MM, 106.68 * MM],
    turns: 2,
    value: 'red',
  });

  await director.caption('W draws a wire: it ends by itself on a pin');
  await wire(director, [
    [81.28, 106.68],
    [90.17, 106.68],
  ]);
  await wire(director, [
    [97.79, 106.68],
    [105.41, 106.68],
  ]);
  await director.caption('A wire that ends in the open ends with Enter');
  await wire(
    director,
    [
      [81.28, 104.14],
      [86.36, 100.33],
    ],
    true,
  );
  await director.caption('P places a power port: +5V and GND connect everywhere by name');
  await power(director, '+5V', [81.28, 106.68]);
  await power(director, 'GND', [86.36, 100.33]);
  await power(director, 'GND', [113.03, 106.68]);

  await director.caption('The electrical rules check finds open pins and wrong connections');
  await director.click(page.getByTestId('action-erc'));
  await expect(page.getByTestId('erc-panel')).toContainText('No problems found');
  await director.pause(1200);
  await shoot(director, page.locator('.workspace__main'), 'schematic');
  await save(director);

  // Part 2: the board.
  director.chapter('board');
  await director.caption('The board: bring the parts over from the schematic');
  const boardDoc = page.locator('[data-testid^="tree-doc:"]', { hasText: 'LED board' }).first();
  const boardBox = await boardDoc.boundingBox();
  await director.glide((boardBox?.x ?? 0) + 40, (boardBox?.y ?? 0) + 12);
  await openDocument(page, 'LED board');
  await expect(page.getByTestId('viewer')).toHaveAttribute('data-kind', 'pcb');
  await expect(page.getByTestId('board-guide')).toBeVisible();
  await director.caption('A new board opens with its guide: five steps that tick themselves off');
  await director.pause(1800);
  await director.click(page.getByTestId('board-guide-close'));
  await director.caption('The board: bring the parts over from the schematic');
  await director.click(page.getByTestId('board-update'));
  await expect(page.getByTestId('sync-list')).toBeVisible();
  await director.pause(1500);
  await shoot(director, page.getByTestId('sync-dialog'), 'update');
  await director.click(page.getByTestId('sync-apply'));
  await expect(page.getByTestId('sync-dialog')).toBeHidden();
  await save(director);
  await director.click(page.getByTestId('viewer-fit'));
  await settle(page);

  await director.caption('The new parts wait below the board: drag each one into place');
  await viewerCanvas(page).focus();
  await director.key('Escape', 'Esc');
  const board = readBoard();
  for (const [designator, target] of [
    ['J1', [5, 8.75]],
    ['R1', [15, 10]],
    ['D1', [23.75, 10]],
  ] as [string, Point][]) {
    const fp = board.footprints.find((f) => f.designator === designator);
    if (fp === undefined) {
      throw new Error(`no ${designator} on the board`);
    }
    await director.drag(fp.at, [target[0] * MM, target[1] * MM]);
  }
  await director.caption('R turns the LED, so its anode faces the resistor');
  await viewerCanvas(page).focus();
  await director.key('r');
  await director.key('r');
  await director.key('Escape', 'Esc');
  await director.click(page.getByTestId('viewer-fit'));
  await settle(page);
  await shoot(director, page.locator('.viewer__area'), 'placed');
  await save(director);

  await director.caption('X routes a track: click the pad, then the pad it goes to');
  const placed = readBoard();
  await viewerCanvas(page).focus();
  await director.key('x');
  await director.clickAt(padAt(placed, 'J1', '1'));
  await expect(page.getByTestId('route-status')).toBeVisible();
  await director.hover(padAt(placed, 'R1', '1'));
  await page.waitForTimeout(400);
  await shoot(director, page.locator('.viewer__area'), 'routing');
  await director.clickAt(padAt(placed, 'R1', '1'));
  await director.key('Escape', 'Esc');
  await page.keyboard.press('Escape');

  await director.caption('Z draws a copper zone: ground on both sides of the board');
  await viewerCanvas(page).focus();
  // Out a little, so the corners are clear of the tools and messages.
  await director.zoom([15 * MM, 10 * MM], -2);
  await director.key('z');
  for (const [x, y] of [
    [0, 0],
    [30, 0],
    [30, 20],
    [0, 20],
  ] as Point[]) {
    await director.clickAt([x * MM, y * MM]);
  }
  await director.key('Enter', '↵');
  const zone = page.getByTestId('zone-dialog');
  await expect(zone).toBeVisible();
  await director.choose(page.getByTestId('zone-net'), { label: 'GND' });
  await director.click(page.getByTestId('zone-layer-cu.bottom'));
  await expect(page.getByTestId('zone-layer-cu.bottom')).toBeChecked();
  await shoot(director, zone, 'zone');
  await director.click(page.getByTestId('zone-save'));
  await expect(zone).toBeHidden();
  await director.click(page.getByTestId('board-fill'));
  await settle(page);

  await director.caption('The autorouter routes what is left');
  await director.click(page.getByTestId('board-autorouter'));
  await expect(page.getByTestId('autoroute-builtin')).toBeVisible();
  await director.click(page.getByTestId('autoroute-start'));
  await expect(page.getByTestId('autoroute-result')).toContainText('routed', { timeout: 60_000 });
  await director.pause(1000);
  await director.click(page.getByTestId('autoroute-apply'));
  await expect(page.getByTestId('autorouter-dialog')).toBeHidden();
  await director.click(page.getByTestId('board-fill'));
  await settle(page);

  await director.caption('The design rules check: no errors, nothing left unrouted');
  await director.click(page.getByTestId('board-drc'));
  await expect(page.getByTestId('drc-summary')).toContainText('0 errors');
  await expect(page.getByTestId('drc-summary')).toContainText('0 unrouted');
  await director.pause(1500);
  await shoot(director, page.locator('.workspace__main'), 'drc');
  await save(director);

  // Part 3: the 3D view and the files for the board maker.
  director.chapter('outputs');
  await director.caption('The board in 3D, with the models of its parts');
  await director.click(page.getByTestId('viewer-open-3d'));
  const view3d = page.locator('[data-testid="view3d-canvas"][data-ready="true"]');
  await expect(view3d).toBeVisible({ timeout: 30_000 });
  await page.waitForTimeout(1500);
  await director.pause(1500);
  await shoot(director, page.locator('.workspace__main'), '3d');

  await director.caption('Outputs makes the Gerber, drill and assembly files in one go');
  await director.click(page.getByTestId('toolbar-outputs'));
  await expect(page.getByTestId('output-job')).toBeVisible();
  await director.click(page.getByTestId('outputs-generate'));
  const list = page.getByTestId('outputs-list');
  await expect(list.locator('[data-status="done"]').first()).toBeVisible({ timeout: 60_000 });
  await expect(list.locator('[data-status="running"], [data-status="waiting"]')).toHaveCount(0, {
    timeout: 60_000,
  });
  await director.pause(1500);
  await shoot(director, page.locator('.workspace__main'), 'outputs');

  await director.caption('The Gerber viewer shows the files as the board maker will read them');
  await director.click(page.getByTestId('outputs-gerber-viewer'));
  await expect(page.getByTestId('gerber-canvas')).toHaveAttribute('data-ready', 'true', {
    timeout: 30_000,
  });
  await page.waitForTimeout(500);
  await director.pause(2500);
  await shoot(director, page.locator('.workspace__main'), 'gerbers');
  await director.caption('');
  await director.pause(800);
  await close();
  director.cut(recording, 'tutorial');
});
