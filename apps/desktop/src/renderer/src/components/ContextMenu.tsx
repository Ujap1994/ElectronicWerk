/**
 * A context menu at a point of the window: items with an icon, a label and
 * the key that does the same. Arrow keys move, Enter runs, Escape or a
 * click elsewhere closes it. It stays inside the window.
 */
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';

import { Icon, type IconName } from './Icon';

export interface MenuAction {
  readonly id: string;
  readonly label: string;
  readonly icon?: IconName;
  /** The key that does the same (shown at the right). */
  readonly shortcut?: string;
  /** A longer explanation (tooltip). */
  readonly tip?: string;
  readonly disabled?: boolean;
  readonly danger?: boolean;
  readonly run: () => void;
}

/** A line between groups of items. */
export const SEPARATOR = 'separator';

export type MenuEntry = MenuAction | typeof SEPARATOR;

/** Leaves out separators at the ends and next to each other. */
export function tidy(entries: readonly (MenuEntry | null | false)[]): MenuEntry[] {
  const out: MenuEntry[] = [];
  for (const entry of entries) {
    if (entry === null || entry === false) {
      continue;
    }
    if (entry === SEPARATOR && (out.length === 0 || out[out.length - 1] === SEPARATOR)) {
      continue;
    }
    out.push(entry);
  }
  while (out[out.length - 1] === SEPARATOR) {
    out.pop();
  }
  return out;
}

export function ContextMenu({
  x,
  y,
  entries,
  label,
  testId = 'context-menu',
  itemPrefix,
  onClose,
}: {
  readonly x: number;
  readonly y: number;
  readonly entries: readonly MenuEntry[];
  readonly label: string;
  readonly testId?: string;
  /** Test ids of the items: this prefix and the item id (default: the menu's test id and `-`). */
  readonly itemPrefix?: string;
  readonly onClose: () => void;
}): ReactNode {
  const ref = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);

  // Inside the window: flip to the left or up where there is no room.
  useLayoutEffect(() => {
    const menu = ref.current;
    if (menu === null) {
      return;
    }
    const { width, height } = menu.getBoundingClientRect();
    const left = x + width > window.innerWidth - 4 ? Math.max(4, x - width) : x;
    const top = y + height > window.innerHeight - 4 ? Math.max(4, y - height) : y;
    setPlace({ left, top });
  }, [x, y]);

  // Once shown (a hidden menu takes no focus), the first item has the focus.
  useEffect(() => {
    if (place !== null) {
      ref.current?.querySelector<HTMLButtonElement>('.menu__item:not(:disabled)')?.focus();
    }
  }, [place]);

  useEffect(() => {
    const close = (event: Event): void => {
      if (event.target instanceof Node && ref.current?.contains(event.target) === true) {
        return;
      }
      onClose();
    };
    const blur = (): void => {
      onClose();
    };
    // Escape closes the menu wherever the focus is.
    const key = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', key, true);
    window.addEventListener('pointerdown', close, true);
    window.addEventListener('wheel', close, true);
    window.addEventListener('blur', blur);
    window.addEventListener('resize', blur);
    return () => {
      window.removeEventListener('pointerdown', close, true);
      window.removeEventListener('wheel', close, true);
      window.removeEventListener('blur', blur);
      window.removeEventListener('resize', blur);
      window.removeEventListener('keydown', key, true);
    };
  }, [onClose]);

  const move = (step: 1 | -1): void => {
    const items = [
      ...(ref.current?.querySelectorAll<HTMLButtonElement>('.menu__item:not(:disabled)') ?? []),
    ];
    if (items.length === 0) {
      return;
    }
    const index = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = items[(index + step + items.length) % items.length];
    next?.focus();
  };

  return (
    <div
      ref={ref}
      className="menu menu--context"
      role="menu"
      aria-label={label}
      data-testid={testId}
      style={{
        left: `${String(place?.left ?? x)}px`,
        top: `${String(place?.top ?? y)}px`,
        visibility: place === null ? 'hidden' : 'visible',
      }}
      onContextMenu={(event) => {
        event.preventDefault();
      }}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === 'Escape') {
          event.preventDefault();
          onClose();
        } else if (event.key === 'ArrowDown') {
          event.preventDefault();
          move(1);
        } else if (event.key === 'ArrowUp') {
          event.preventDefault();
          move(-1);
        } else if (event.key === 'Tab') {
          event.preventDefault();
          move(event.shiftKey ? -1 : 1);
        }
      }}
    >
      {entries.map((entry, index) =>
        entry === SEPARATOR ? (
          <hr key={`separator-${String(index)}`} className="menu__separator" />
        ) : (
          <button
            key={entry.id}
            type="button"
            role="menuitem"
            className="menu__item"
            disabled={entry.disabled}
            title={entry.tip}
            data-danger={entry.danger === true}
            data-testid={`${itemPrefix ?? `${testId}-`}${entry.id}`}
            onClick={() => {
              onClose();
              entry.run();
            }}
          >
            {entry.icon === undefined ? (
              <span className="menu__icon" aria-hidden="true" />
            ) : (
              <Icon name={entry.icon} size={16} />
            )}
            <span className="menu__label">{entry.label}</span>
            {entry.shortcut !== undefined && entry.shortcut !== '' && (
              <kbd className="menu__key">{entry.shortcut}</kbd>
            )}
          </button>
        ),
      )}
    </div>
  );
}
