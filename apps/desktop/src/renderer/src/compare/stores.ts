/** The version comparison the command palette opens (set by the workspace). */
import { Store } from '../schematic/stores';

export const compareCommand = new Store<(() => void) | null>(null);
