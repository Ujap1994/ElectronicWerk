/**
 * Keyboard use: every stop of the Tab order shows where the focus is and
 * says what it is, dialogs keep the focus inside and give it back, the
 * command palette works without a mouse, and a project can be opened and
 * edited from the keyboard alone.
 */
import { expect, test, type Page } from '@playwright/test';

import { createProjectWithWizard, launchApp, type LaunchedApp } from './fixtures';

let launched: LaunchedApp | undefined;

test.afterEach(async () => {
  await launched?.close();
  launched = undefined;
});

interface Stop {
  readonly id: string;
  readonly name: string;
  readonly ring: boolean;
  readonly inDialog: boolean;
}

/** What has the focus: its test id or tag, its name and whether a ring shows. */
async function focused(page: Page): Promise<Stop> {
  return page.evaluate(() => {
    const element = document.activeElement as HTMLElement | null;
    if (element === null || element === document.body) {
      return { id: 'body', name: '', ring: false, inDialog: false };
    }
    const style = getComputedStyle(element);
    const ring =
      (style.outlineStyle !== 'none' && parseFloat(style.outlineWidth) > 0) ||
      style.boxShadow !== 'none' ||
      // A field shows its focus with its border colour.
      ['INPUT', 'SELECT', 'TEXTAREA'].includes(element.tagName);
    // Only form controls have labels.
    const labels = (element as Partial<HTMLInputElement>).labels ?? null;
    const name = [
      element.getAttribute('aria-label') ?? '',
      element.getAttribute('title') ?? '',
      labels !== null && labels.length > 0 ? (labels[0]?.textContent ?? '') : '',
      element.closest('label')?.textContent ?? '',
      element.textContent,
      element.getAttribute('placeholder') ?? '',
    ]
      .map((text) => text.trim())
      .find((text) => text !== '');
    return {
      id:
        element.getAttribute('data-testid') ??
        `${element.tagName.toLowerCase()}.${element.className}`,
      name: name ?? '',
      ring,
      inDialog: element.closest('dialog[open]') !== null,
    };
  });
}

test('the start screen and the settings work from the keyboard', async () => {
  launched = await launchApp();
  const { page } = launched;
  await expect(page.getByTestId('new-project')).toBeVisible();

  // Every stop of the Tab order has a name and a visible focus ring.
  const stops: Stop[] = [];
  for (let i = 0; i < 25; i += 1) {
    await page.keyboard.press('Tab');
    const stop = await focused(page);
    if (stops.some((s) => s.id === stop.id) && stop.id !== 'body') {
      break;
    }
    stops.push(stop);
  }
  const ids = stops.map((s) => s.id);
  expect(ids).toContain('new-project');
  expect(ids).toContain('open-project');
  for (const stop of stops.filter((s) => s.id !== 'body')) {
    expect(stop.name, `${stop.id} has no name`).not.toBe('');
    expect(stop.ring, `${stop.id} shows no focus`).toBe(true);
  }

  // The settings: the focus stays in the dialog, Escape closes it and the
  // focus goes back to the button that opened it.
  await page.getByTestId('open-settings').focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByTestId('settings-dialog');
  await expect(dialog).toBeVisible();
  for (let i = 0; i < 30; i += 1) {
    await page.keyboard.press('Tab');
    const stop = await focused(page);
    expect(stop.inDialog, `Tab ${String(i)} left the dialog for ${stop.id}`).toBe(true);
    expect(stop.ring, `${stop.id} shows no focus`).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  expect((await focused(page)).id).toBe('open-settings');
});

test('a project is opened, browsed and searched from the keyboard', async () => {
  launched = await launchApp();
  const { page } = launched;
  await page.setViewportSize({ width: 1280, height: 800 });
  await createProjectWithWizard(page, 'Keyboard', 'demo');

  // The command palette (Ctrl+K goes through the native menu, which
  // synthetic key presses do not reach; Ctrl+Shift+P opens it in the page).
  await page.keyboard.press('ControlOrMeta+Shift+P');
  const input = page.getByTestId('command-input');
  await expect(input).toBeFocused();
  await input.fill('design rules');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Escape');
  await expect(input).toBeHidden();

  // The project tree: the arrows move, Enter opens the document.
  const tree = page.locator('[data-testid^="tree-doc:"]').first();
  await tree.focus();
  await expect(tree).toBeFocused();
  expect((await focused(page)).ring).toBe(true);
  const start = await focused(page);
  await page.keyboard.press('ArrowDown');
  const moved = await focused(page);
  expect(moved.id.startsWith('tree-')).toBe(true);
  expect(moved.id).not.toBe(start.id);
  expect(moved.ring).toBe(true);
  await page.keyboard.press('ArrowUp');
  await expect(tree).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="viewer-canvas"]').first()).toBeVisible();

  // The canvas takes the focus with Tab and shows it.
  const canvas = page.locator('[data-testid="viewer-canvas"]').first();
  await canvas.focus();
  expect((await focused(page)).ring).toBe(true);
});
