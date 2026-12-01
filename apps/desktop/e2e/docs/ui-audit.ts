/**
 * A check of the visible UI for cut-off controls and texts, run before each
 * documentation screenshot when `EW_UI_AUDIT=<folder>` is set (in English and
 * German, whose texts are longer). It reports:
 *
 * - `outside`: a control (or its label) reaches out of a container that
 *   hides its overflow, or out of the window;
 * - `select`: the chosen entry of a drop-down list is wider than the list;
 * - `placeholder` / `value`: the hint or the value of a short field does not
 *   fit;
 * - `text`: the text of a button, tab, label or table header is cut off;
 * - `name`: a control has no accessible name (no text, label, `aria-label`
 *   or `title`), so a screen reader cannot say what it does;
 * - `contrast`: a text is below the WCAG AA contrast against its background
 *   (4.5:1, or 3:1 for large text); `missing` is the ratio's shortfall in
 *   hundredths.
 */
import type { Page } from '@playwright/test';

export interface AuditFinding {
  readonly kind: 'outside' | 'select' | 'placeholder' | 'value' | 'text' | 'name' | 'contrast';
  /** Test id, else tag and class. */
  readonly element: string;
  /** The text concerned. */
  readonly text: string;
  /** How many pixels are missing. */
  readonly missing: number;
}

/** Runs in the page. */
function audit(): AuditFinding[] {
  const findings: AuditFinding[] = [];
  const canvas = document.createElement('canvas').getContext('2d');
  const describe = (element: Element): string => {
    const id = element.closest('[data-testid]')?.getAttribute('data-testid');
    const own = element.getAttribute('data-testid');
    const classes = (element.getAttribute('class') ?? '').trim();
    const name = `${element.tagName.toLowerCase()}${classes === '' ? '' : `.${classes.replace(/\s+/gu, '.')}`}`;
    return own ?? (id === null || id === undefined ? name : `${id} › ${name}`);
  };
  const shown = (element: Element): boolean => {
    if (element.closest('[inert], [aria-hidden="true"]') !== null) {
      return false;
    }
    const box = element.getBoundingClientRect();
    // Texts only for screen readers are 1 px wide.
    if (box.width <= 1.5 || box.height <= 1.5) {
      return false;
    }
    const style = getComputedStyle(element);
    return style.visibility !== 'hidden' && style.opacity !== '0' && style.clipPath === 'none';
  };
  const textWidth = (text: string, element: Element): number => {
    if (canvas === null) {
      return 0;
    }
    const style = getComputedStyle(element);
    canvas.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    return canvas.measureText(text).width;
  };
  const inner = (element: HTMLElement): number => {
    const style = getComputedStyle(element);
    return element.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  };
  const add = (finding: AuditFinding): void => {
    if (finding.missing >= 2) {
      findings.push({ ...finding, missing: Math.round(finding.missing) });
    }
  };

  // Controls that reach out of a container hiding its overflow.
  const controls = document.querySelectorAll<HTMLElement>(
    'input:not([type="checkbox"]):not([type="radio"]):not([type="hidden"]):not([type="range"]), select, textarea, button, [role="tab"]',
  );
  for (const control of controls) {
    if (!shown(control)) {
      continue;
    }
    const box = control.getBoundingClientRect();
    let missing = Math.max(0, box.right - window.innerWidth, -box.left);
    for (let parent = control.parentElement; parent !== null; parent = parent.parentElement) {
      const style = getComputedStyle(parent);
      if (style.overflowX === 'visible') {
        continue;
      }
      const frame = parent.getBoundingClientRect();
      // Scrolling containers: only the side the user cannot scroll to.
      const scrolls = style.overflowX === 'auto' || style.overflowX === 'scroll';
      const out = scrolls
        ? Math.max(0, frame.left - box.left - parent.scrollLeft)
        : Math.max(0, box.right - frame.right, frame.left - box.left);
      missing = Math.max(missing, out);
      if (scrolls && parent.scrollWidth > parent.clientWidth + 1) {
        // A container that scrolls sideways is a problem of its own.
        add({
          kind: 'outside',
          element: describe(parent),
          text: 'scrolls sideways',
          missing: parent.scrollWidth - parent.clientWidth,
        });
      }
      // The scrolling container brings the control into view: the frames
      // around it do not cut it off.
      if (scrolls) {
        break;
      }
    }
    add({
      kind: 'outside',
      element: describe(control),
      text: control.textContent.trim().slice(0, 60),
      missing,
    });
  }

  // Drop-down lists whose chosen entry does not fit.
  for (const select of document.querySelectorAll<HTMLSelectElement>('select')) {
    if (!shown(select)) {
      continue;
    }
    const text = select.selectedOptions[0]?.text ?? '';
    // The arrow takes about 18 px unless the padding makes room for it.
    const style = getComputedStyle(select);
    const arrow = parseFloat(style.paddingRight) >= 16 ? 0 : 18;
    add({
      kind: 'select',
      element: describe(select),
      text,
      missing: textWidth(text, select) - (inner(select) - arrow),
    });
  }

  // Fields whose hint or value does not fit (short values only: a long
  // text in a long field is expected to scroll).
  for (const input of document.querySelectorAll<HTMLInputElement>(
    'input:not([type="checkbox"]):not([type="radio"]):not([type="hidden"]):not([type="range"]):not([type="color"]):not([type="file"])',
  )) {
    if (!shown(input)) {
      continue;
    }
    if (input.value === '' && input.placeholder !== '') {
      add({
        kind: 'placeholder',
        element: describe(input),
        text: input.placeholder,
        missing: textWidth(input.placeholder, input) - inner(input),
      });
    } else if (input.value.length > 0 && input.value.length <= 24) {
      add({
        kind: 'value',
        element: describe(input),
        text: input.value,
        missing: textWidth(input.value, input) - inner(input),
      });
    }
  }

  // Cut-off texts of buttons, tabs, labels and headers.
  for (const element of document.querySelectorAll<HTMLElement>(
    'button, [role="tab"], label, legend, th, .field__label, .toolbar__label, h1, h2, h3, h4',
  )) {
    if (!shown(element) || element.closest('svg') !== null) {
      continue;
    }
    const style = getComputedStyle(element);
    const clips = style.overflowX !== 'visible' || style.textOverflow === 'ellipsis';
    if (!clips) {
      continue;
    }
    const text = element.textContent.trim();
    if (text === '') {
      continue;
    }
    add({
      kind: 'text',
      element: describe(element),
      text: text.slice(0, 80),
      missing: element.scrollWidth - element.clientWidth,
    });
  }

  // Controls without an accessible name.
  for (const control of document.querySelectorAll<HTMLElement>(
    'button, a[href], input:not([type="hidden"]), select, textarea, [role="button"], [role="tab"], [role="checkbox"], [role="menuitem"]',
  )) {
    if (!shown(control)) {
      continue;
    }
    const labelled =
      (control.getAttribute('aria-label') ?? '').trim() !== '' ||
      (control.getAttribute('title') ?? '').trim() !== '' ||
      (control.getAttribute('aria-labelledby') ?? '') !== '' ||
      ((control as HTMLInputElement).labels?.length ?? 0) > 0 ||
      control.closest('label') !== null ||
      (control.tagName === 'INPUT' &&
        ['button', 'submit'].includes((control as HTMLInputElement).type) &&
        (control as HTMLInputElement).value !== '') ||
      control.textContent.trim() !== '';
    if (!labelled) {
      findings.push({ kind: 'name', element: describe(control), text: '', missing: 1 });
    }
  }

  // Texts with too little contrast against their background.
  const rgba = (color: string): [number, number, number, number] | null => {
    const match = /rgba?\(([^)]+)\)/u.exec(color);
    if (match === null) {
      return null;
    }
    const parts = (match[1] ?? '')
      .split(/[\s,/]+/u)
      .filter((p) => p !== '')
      .map(Number);
    return [parts[0] ?? 0, parts[1] ?? 0, parts[2] ?? 0, parts[3] ?? 1];
  };
  const luminance = ([r, g, b]: [number, number, number, number]): number => {
    const channel = (c: number): number => {
      const v = c / 255;
      return v <= 0.039_28 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
  };
  const background = (element: Element): [number, number, number, number] | null => {
    for (let node: Element | null = element; node !== null; node = node.parentElement) {
      const style = getComputedStyle(node);
      // Images, gradients and canvases behind a text: no judgement.
      if (style.backgroundImage !== 'none') {
        return null;
      }
      const color = rgba(style.backgroundColor);
      if (color !== null && color[3] >= 0.99) {
        return color;
      }
      if (color !== null && color[3] > 0.01) {
        return null;
      }
    }
    return rgba(getComputedStyle(document.body).backgroundColor);
  };
  const seen = new Set<string>();
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const element = node.parentElement;
    const text = (node.textContent ?? '').trim();
    if (element === null || text === '' || !shown(element) || element.closest('svg') !== null) {
      continue;
    }
    const style = getComputedStyle(element);
    const color = rgba(style.color);
    const back = background(element);
    // Disabled controls are exempt (WCAG 1.4.3).
    if (
      color === null ||
      back === null ||
      element.closest(':disabled, [aria-disabled="true"]') !== null
    ) {
      continue;
    }
    const opacity = parseFloat(style.opacity);
    const alpha = color[3] * (Number.isNaN(opacity) ? 1 : opacity);
    const mixed: [number, number, number, number] = [
      color[0] * alpha + back[0] * (1 - alpha),
      color[1] * alpha + back[1] * (1 - alpha),
      color[2] * alpha + back[2] * (1 - alpha),
      1,
    ];
    const [hi, lo] = [luminance(mixed), luminance(back)].sort((a, b) => b - a) as [number, number];
    const ratio = (hi + 0.05) / (lo + 0.05);
    const size = parseFloat(style.fontSize);
    const large = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
    const needed = large ? 3 : 4.5;
    const key = `${describe(element)}|${style.color}|${String(back)}`;
    if (ratio < needed && !seen.has(key)) {
      seen.add(key);
      findings.push({
        kind: 'contrast',
        element: describe(element),
        text: `${text.slice(0, 40)} (${ratio.toFixed(2)}:1 < ${String(needed)}:1)`,
        missing: Math.round((needed - ratio) * 100),
      });
    }
  }
  return findings;
}

/** The findings of the page as it is now. */
export async function auditPage(page: Page): Promise<AuditFinding[]> {
  return page.evaluate(audit);
}
