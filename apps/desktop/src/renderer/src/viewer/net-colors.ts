/** Whether the viewers draw net colours (for the session). */
import { Store } from '../schematic/stores';

export const netColorsShown = new Store<boolean>(true);

const LAYERS_OPEN_KEY = 'ew.viewer.layersOpen';

function readLayersOpen(): boolean {
  try {
    return window.localStorage.getItem(LAYERS_OPEN_KEY) !== 'false';
  } catch {
    return true;
  }
}

/** Whether the layer panel beside the drawing is open (kept across sessions). */
export const layersOpen = new Store<boolean>(readLayersOpen());

export function setLayersOpen(open: boolean): void {
  layersOpen.set(open);
  try {
    window.localStorage.setItem(LAYERS_OPEN_KEY, String(open));
  } catch {
    // Without storage the panel opens again next time.
  }
}
