/**
 * Favourite parts and the parts used last, as `library:name` of the base
 * library, kept on this computer (they are the same in every project).
 */
import { Store } from '../schematic/stores';

const FAVORITES_KEY = 'ew.catalog.favorites';
const RECENT_KEY = 'ew.catalog.recent';
/** How many recently used parts the catalog remembers. */
export const RECENT_LIMIT = 20;

function read(key: string): readonly string[] {
  try {
    const raw: unknown = JSON.parse(window.localStorage.getItem(key) ?? '[]');
    return Array.isArray(raw) ? raw.filter((item): item is string => typeof item === 'string') : [];
  } catch {
    return [];
  }
}

function write(key: string, list: readonly string[]): void {
  try {
    window.localStorage.setItem(key, JSON.stringify(list));
  } catch {
    // Without storage the lists last until the app closes.
  }
}

export const favoriteParts = new Store<readonly string[]>(read(FAVORITES_KEY));
export const recentParts = new Store<readonly string[]>(read(RECENT_KEY));

/** The key of a catalog entry. */
export function partKey(library: string, name: string): string {
  return `${library}:${name}`;
}

export function toggleFavorite(key: string): void {
  const list = favoriteParts.get();
  const next = list.includes(key) ? list.filter((item) => item !== key) : [key, ...list];
  favoriteParts.set(next);
  write(FAVORITES_KEY, next);
}

/** A part was added or placed: it goes to the front of the recent parts. */
export function markUsed(key: string): void {
  const next = [key, ...recentParts.get().filter((item) => item !== key)].slice(0, RECENT_LIMIT);
  recentParts.set(next);
  write(RECENT_KEY, next);
}
