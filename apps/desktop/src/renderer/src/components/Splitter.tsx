/**
 * A handle on the edge between two panels: drag it (or use the arrow keys
 * when it has the focus) to make a side panel wider or narrower; a
 * double-click goes back to the default width. The width is kept on this
 * computer.
 */
import { useSyncExternalStore, type ReactNode } from 'react';

import { Store } from '../schematic/stores';

export interface PanelWidth {
  readonly key: string;
  readonly fallback: number;
  readonly min: number;
  readonly max: number;
}

/** The project tree on the left of the workspace. */
export const TREE_WIDTH: PanelWidth = {
  key: 'ew.layout.treeWidth',
  fallback: 300,
  min: 200,
  max: 560,
};

/** The layers and properties beside the drawing. */
export const SIDE_WIDTH: PanelWidth = {
  key: 'ew.layout.sideWidth',
  fallback: 280,
  min: 220,
  max: 560,
};

const stores = new Map<string, Store<number>>();

function storeOf(panel: PanelWidth): Store<number> {
  let store = stores.get(panel.key);
  if (store === undefined) {
    let initial = panel.fallback;
    try {
      const saved = Number(window.localStorage.getItem(panel.key));
      if (Number.isFinite(saved) && saved >= panel.min && saved <= panel.max) {
        initial = saved;
      }
    } catch {
      // Without storage the default width.
    }
    store = new Store(initial);
    stores.set(panel.key, store);
  }
  return store;
}

function setWidth(panel: PanelWidth, width: number): void {
  const value = Math.round(Math.min(panel.max, Math.max(panel.min, width)));
  storeOf(panel).set(value);
  try {
    window.localStorage.setItem(panel.key, String(value));
  } catch {
    // The width lasts until the app closes.
  }
}

/** The width of a panel (CSS pixels), following the user's choice. */
export function usePanelWidth(panel: PanelWidth): number {
  const store = storeOf(panel);
  return useSyncExternalStore(store.subscribe, store.get);
}

export function Splitter({
  panel,
  side,
  label,
  testId,
}: {
  readonly panel: PanelWidth;
  /** Where the panel is: dragging towards it makes it narrower. */
  readonly side: 'left' | 'right';
  readonly label: string;
  readonly testId: string;
}): ReactNode {
  const width = usePanelWidth(panel);
  const sign = side === 'left' ? 1 : -1;
  return (
    <div
      className={`splitter splitter--${side}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      aria-valuemin={panel.min}
      aria-valuemax={panel.max}
      tabIndex={0}
      title={label}
      data-testid={testId}
      onPointerDown={(event) => {
        if (event.button !== 0) {
          return;
        }
        event.preventDefault();
        const handle = event.currentTarget;
        handle.setPointerCapture(event.pointerId);
        const startX = event.clientX;
        const startWidth = width;
        const move = (moved: PointerEvent): void => {
          setWidth(panel, startWidth + sign * (moved.clientX - startX));
        };
        const up = (): void => {
          handle.removeEventListener('pointermove', move);
          handle.removeEventListener('pointerup', up);
          handle.removeEventListener('pointercancel', up);
        };
        handle.addEventListener('pointermove', move);
        handle.addEventListener('pointerup', up);
        handle.addEventListener('pointercancel', up);
      }}
      onDoubleClick={() => {
        setWidth(panel, panel.fallback);
      }}
      onKeyDown={(event) => {
        const step = event.shiftKey ? 40 : 10;
        if (event.key === 'ArrowLeft') {
          event.preventDefault();
          setWidth(panel, width - sign * step);
        } else if (event.key === 'ArrowRight') {
          event.preventDefault();
          setWidth(panel, width + sign * step);
        } else if (event.key === 'Home') {
          event.preventDefault();
          setWidth(panel, panel.fallback);
        }
      }}
    />
  );
}
