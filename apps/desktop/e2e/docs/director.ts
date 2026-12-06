/**
 * Directs a documentation scenario for pictures or for a screen video.
 *
 * For pictures the steps run at test speed. For a video
 * (`EW_DOCS_VIDEO=<folder>`) they run at a pace a viewer can follow: the
 * pointer glides and is drawn (Playwright records no pointer), pressed keys
 * show as a badge, every step has a caption, and the recording is cut into
 * chapters afterwards.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, rmSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

import type { Locator, Page } from '@playwright/test';

import { settle, toScreen, viewerCanvas, type Point } from '../viewer-helpers';

/** The folder for videos, or `''` for pictures. */
export const VIDEO_DIR = process.env['EW_DOCS_VIDEO'] ?? '';

/** The size of the recorded window. */
export const VIDEO_SIZE = { width: 1280, height: 800 };

/**
 * Drawn over the app in a video: pointer, click ring, key badge and caption.
 * The app's content security policy allows no style sheets of ours, so the
 * styles are set one by one; the layer is a popover so it can rise above
 * the app's own dialogs (`raise`).
 */
const OVERLAY = `
(() => {
  if (document.getElementById('ew-tour')) return;
  const css = (element, styles) => Object.assign(element.style, styles);
  const root = document.createElement('div');
  root.id = 'ew-tour';
  root.setAttribute('popover', 'manual');
  css(root, { position: 'fixed', inset: '0', width: '100vw', height: '100vh', margin: '0',
    padding: '0', border: '0', background: 'transparent', overflow: 'visible',
    pointerEvents: 'none' });
  const ns = 'http://www.w3.org/2000/svg';
  const pointer = document.createElementNS(ns, 'svg');
  pointer.setAttribute('viewBox', '0 0 24 24');
  pointer.setAttribute('width', '26');
  pointer.setAttribute('height', '26');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', 'M3 2 L3 19 L7.5 14.8 L10.6 21.6 L13.6 20.3 L10.6 13.6 L16.8 13.6 Z');
  path.setAttribute('fill', '#fff');
  path.setAttribute('stroke', '#000');
  path.setAttribute('stroke-width', '1.4');
  path.setAttribute('stroke-linejoin', 'round');
  pointer.appendChild(path);
  css(pointer, { position: 'fixed', left: '0', top: '0', transform: 'translate(-100px, -100px)',
    filter: 'drop-shadow(0 1px 2px rgba(0,0,0,.45))', zIndex: '3' });
  const ring = document.createElement('div');
  css(ring, { position: 'fixed', left: '0', top: '0', width: '34px', height: '34px',
    margin: '-17px 0 0 -17px', borderRadius: '50%', border: '3px solid #f5a623',
    opacity: '0', zIndex: '2' });
  const bar = document.createElement('div');
  css(bar, { position: 'fixed', left: '50%', bottom: '46px', transform: 'translateX(-50%)',
    display: 'flex', gap: '10px', alignItems: 'center', maxWidth: '80vw', zIndex: '1' });
  const caption = document.createElement('div');
  caption.id = 'ew-tour-caption';
  css(caption, { background: 'rgba(16, 22, 28, .86)', color: '#fff',
    font: '500 18px/1.35 -apple-system, "Segoe UI", system-ui, sans-serif',
    padding: '10px 18px', borderRadius: '10px', opacity: '0', transition: 'opacity .25s',
    textAlign: 'center' });
  const key = document.createElement('div');
  key.id = 'ew-tour-key';
  css(key, { background: '#fff', color: '#10161c', border: '2px solid #10161c',
    borderBottomWidth: '4px', borderRadius: '8px', padding: '4px 12px',
    font: '700 18px/1.2 ui-monospace, Menlo, monospace', opacity: '0',
    transition: 'opacity .2s' });
  bar.append(caption, key);
  root.append(ring, bar, pointer);
  document.body.appendChild(root);
  root.showPopover();
  window.__ewTourRaise = () => {
    // The last shown popover or dialog is on top.
    if (root.matches(':popover-open')) root.hidePopover();
    root.showPopover();
  };
  window.addEventListener('mousemove', (e) => {
    pointer.style.transform = 'translate(' + (e.clientX - 3) + 'px,' + (e.clientY - 2) + 'px)';
  }, true);
  window.addEventListener('mousedown', (e) => {
    window.__ewTourRaise();
    ring.style.left = e.clientX + 'px';
    ring.style.top = e.clientY + 'px';
    ring.animate([{ opacity: 1, transform: 'scale(.4)' }, { opacity: 0, transform: 'scale(1.4)' }],
      { duration: 450, easing: 'ease-out' });
  }, true);
})();
`;

interface Mark {
  readonly name: string;
  readonly at: number;
}

export class Director {
  readonly video = VIDEO_DIR !== '';
  private readonly started = Date.now();
  private readonly marks: Mark[] = [];
  private pointer: Point = [640, 400];

  constructor(readonly page: Page) {}

  /** Puts the pointer and caption layer into the window (video only). */
  async prepare(): Promise<void> {
    if (this.video) {
      await this.page.evaluate(OVERLAY);
      await this.page.mouse.move(this.pointer[0], this.pointer[1]);
    }
  }

  /** Starts a chapter: the video is cut here. */
  chapter(name: string): void {
    this.marks.push({ name, at: Date.now() - this.started });
  }

  /** Shows what the next step does. */
  async caption(text: string): Promise<void> {
    if (!this.video) {
      return;
    }
    await this.raise();
    await this.page.evaluate((value) => {
      const caption = document.getElementById('ew-tour-caption');
      if (caption !== null) {
        caption.textContent = value;
        caption.style.opacity = value === '' ? '0' : '1';
      }
    }, text);
    await this.pause(Math.min(2600, 900 + text.length * 28));
  }

  /** Puts the overlay above dialogs opened since (video only). */
  private async raise(): Promise<void> {
    await this.page.evaluate(() => {
      (window as unknown as { __ewTourRaise?: () => void }).__ewTourRaise?.();
    });
  }

  /** Waits so a viewer can follow (video only). */
  async pause(ms = 600): Promise<void> {
    if (this.video) {
      await this.page.waitForTimeout(ms);
    }
  }

  /** Moves the pointer smoothly to a screen point. */
  async glide(x: number, y: number): Promise<void> {
    const [fx, fy] = this.pointer;
    this.pointer = [x, y];
    if (!this.video) {
      await this.page.mouse.move(x, y, { steps: 2 });
      return;
    }
    await this.raise();
    const distance = Math.hypot(x - fx, y - fy);
    const steps = Math.max(8, Math.min(45, Math.round(distance / 14)));
    for (let i = 1; i <= steps; i += 1) {
      // Ease in and out.
      const t = i / steps;
      const k = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
      await this.page.mouse.move(fx + (x - fx) * k, fy + (y - fy) * k);
      await this.page.waitForTimeout(12);
    }
  }

  /** Clicks a control (gliding there first in a video). */
  async click(target: Locator): Promise<void> {
    await target.scrollIntoViewIfNeeded();
    const box = await target.boundingBox();
    if (box !== null) {
      await this.glide(box.x + box.width / 2, box.y + box.height / 2);
      await this.pause(200);
    }
    await target.click();
    await this.pause(450);
  }

  /** Types into a field (letter by letter in a video). */
  async fill(target: Locator, text: string): Promise<void> {
    if (!this.video) {
      await target.fill(text);
      return;
    }
    await this.click(target);
    await target.selectText().catch(() => undefined);
    await target.pressSequentially(text, { delay: 70 });
    await this.pause(350);
  }

  /** Chooses an option of a select field. */
  async choose(target: Locator, option: { label: string } | string): Promise<void> {
    if (this.video) {
      const box = await target.boundingBox();
      if (box !== null) {
        await this.glide(box.x + box.width / 2, box.y + box.height / 2);
        await this.pause(300);
      }
    }
    await target.selectOption(option);
    await this.pause(500);
  }

  /** Presses a key; a video shows it as a badge. */
  async key(key: string, label = key.length === 1 ? key.toUpperCase() : key): Promise<void> {
    if (this.video) {
      await this.raise();
      await this.page.evaluate((value) => {
        const badge = document.getElementById('ew-tour-key');
        if (badge !== null) {
          badge.textContent = value;
          badge.style.opacity = '1';
        }
      }, label);
      await this.page.waitForTimeout(350);
    }
    await this.page.keyboard.press(key);
    if (this.video) {
      await this.page.waitForTimeout(450);
      await this.page.evaluate(() => {
        const badge = document.getElementById('ew-tour-key');
        if (badge !== null) {
          badge.style.opacity = '0';
        }
      });
    }
  }

  /** Clicks a design point (nanometres) on the canvas. */
  async clickAt(at: Point): Promise<void> {
    const [x, y] = await toScreen(viewerCanvas(this.page), at);
    await this.glide(x, y);
    // Clicks in quick succession can get lost while the editor updates.
    await this.page.waitForTimeout(this.video ? 250 : 200);
    await this.page.mouse.click(x, y);
    await this.pause(350);
  }

  /** Moves the pointer to a design point (nanometres) on the canvas. */
  async hover(at: Point): Promise<void> {
    const [x, y] = await toScreen(viewerCanvas(this.page), at);
    await this.glide(x, y);
    await this.pause(300);
  }

  /** Drags from one design point to another (nanometres). */
  async drag(from: Point, to: Point): Promise<void> {
    const canvas = viewerCanvas(this.page);
    const [fx, fy] = await toScreen(canvas, from);
    const [tx, ty] = await toScreen(canvas, to);
    await this.glide(fx, fy);
    await this.pause(250);
    await this.page.mouse.down();
    await this.glide(fx + (tx - fx) / 3, fy + (ty - fy) / 3);
    await this.glide(tx, ty);
    await this.pause(200);
    await this.page.mouse.up();
    await this.pause(400);
  }

  /** Zooms with the mouse wheel at a design point (negative: out). */
  async zoom(at: Point, notches: number): Promise<void> {
    const [x, y] = await toScreen(viewerCanvas(this.page), at);
    await this.glide(x, y);
    for (let i = 0; i < Math.abs(notches); i += 1) {
      await this.page.mouse.wheel(0, notches > 0 ? -120 : 120);
      await this.page.waitForTimeout(this.video ? 140 : 30);
    }
    // Points on the canvas are only right once the view stands still.
    await settle(this.page);
    await this.pause(400);
  }

  /**
   * Cuts the recording into its chapters (`<prefix>-<chapter>.webm`) and
   * removes the raw recording. Call after the app is closed.
   */
  cut(recording: string, prefix: string): void {
    if (!this.video || !existsSync(recording)) {
      return;
    }
    const ffmpeg = findFfmpeg();
    mkdirSync(VIDEO_DIR, { recursive: true });
    this.marks.forEach((mark, i) => {
      const next = this.marks[i + 1];
      const from = Math.max(0, mark.at - 300) / 1000;
      const args = ['-y', '-loglevel', 'error', '-ss', from.toFixed(2)];
      if (next !== undefined) {
        args.push('-to', (Math.max(0, next.at - 300) / 1000).toFixed(2));
      }
      args.push(
        '-i',
        recording,
        '-an',
        '-c:v',
        'libvpx-vp9',
        '-crf',
        '38',
        '-b:v',
        '0',
        '-row-mt',
        '1',
        '-deadline',
        'good',
        '-cpu-used',
        '2',
        join(VIDEO_DIR, `${prefix}-${mark.name}.webm`),
      );
      execFileSync(ffmpeg, args);
    });
    rmSync(recording, { force: true });
  }
}

/** Playwright's own ffmpeg (`npx playwright install ffmpeg`). */
function findFfmpeg(): string {
  const caches = [
    process.env['PLAYWRIGHT_BROWSERS_PATH'] ?? '',
    join(homedir(), 'Library/Caches/ms-playwright'),
    join(homedir(), '.cache/ms-playwright'),
    join(homedir(), 'AppData/Local/ms-playwright'),
  ].filter((dir) => dir !== '' && existsSync(dir));
  for (const cache of caches) {
    for (const entry of readdirSync(cache)) {
      if (!entry.startsWith('ffmpeg')) {
        continue;
      }
      for (const name of ['ffmpeg-mac', 'ffmpeg-linux', 'ffmpeg-win64.exe']) {
        const path = join(cache, entry, name);
        if (existsSync(path)) {
          return path;
        }
      }
    }
  }
  throw new Error('no ffmpeg: run "npx playwright install ffmpeg"');
}
