/**
 * Plugins in the user interface: the installed plugins (for the command
 * palette and the settings) and what a plugin command sees when it runs —
 * the document of the editor used last and its selection.
 */
import type { PluginContext, PluginInfo } from '@shared/plugins';

import { Store } from '../schematic/stores';

export const installedPlugins = new Store<readonly PluginInfo[]>([]);

export async function refreshPlugins(): Promise<void> {
  installedPlugins.set(await window.ew.plugins.list());
}

/** The editor a plugin command works on. */
export interface EditorFocus {
  readonly doc: string;
  readonly kind: string;
  readonly selection: () => readonly string[];
}

export const editorFocus = new Store<EditorFocus | null>(null);

/** What a plugin command sees when it starts. */
export function pluginContext(language: string): PluginContext {
  const focus = editorFocus.get();
  return {
    doc: focus?.doc ?? null,
    kind: focus?.kind ?? null,
    selection: focus === null ? [] : [...focus.selection()],
    language,
  };
}
