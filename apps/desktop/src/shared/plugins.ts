/**
 * Plugins: small JavaScript programs that add commands to ElectronicWerk.
 * A plugin is a folder with a manifest (`plugin.json`) and a script. The
 * manifest names the plugin, its commands and its permissions; the script
 * registers a function per command. See docs/guide/plugins.md.
 */
import type { PluginPermission } from './plugin-access';

export type { PluginPermission } from './plugin-access';

/** The version of the plugin interface (`apiVersion` in the manifest). */
export const PLUGIN_API_VERSION = 1;

/** Plugin ids: lower-case letters, digits and dashes. */
const ID = /^[a-z0-9][a-z0-9-]{1,39}$/u;
/** Script names: a file in the plugin folder, no sub-folders. */
const SCRIPT = /^[A-Za-z0-9_.-]+\.js$/u;

export interface PluginCommand {
  /** Unique within the plugin. */
  readonly id: string;
  /** Shown in the command palette. */
  readonly title: string;
}

export interface PluginManifest {
  readonly id: string;
  readonly name: string;
  readonly version: string;
  readonly description: string;
  readonly author: string;
  /** The script, in the plugin folder (default `main.js`). */
  readonly main: string;
  readonly permissions: readonly PluginPermission[];
  readonly commands: readonly PluginCommand[];
  readonly apiVersion: number;
}

/** An installed plugin as the app shows it. */
export interface PluginInfo {
  readonly manifest: PluginManifest;
  readonly enabled: boolean;
}

/** What a plugin command sees when it runs. */
export interface PluginContext {
  /** The document shown in the editor, if any. */
  readonly doc: string | null;
  /** Its kind: `schematic`, `pcb`, … */
  readonly kind: string | null;
  /** The ids of the selected objects in that editor. */
  readonly selection: readonly string[];
  /** The language of the user interface (`en`, `de`). */
  readonly language: string;
}

/** The result of checking a manifest. */
export type ManifestCheck =
  | { readonly ok: true; readonly manifest: PluginManifest }
  | { readonly ok: false; readonly error: string };

const text = (value: unknown, max: number): string | null =>
  typeof value === 'string' && value.trim() !== '' && value.length <= max ? value.trim() : null;

/** Checks a parsed `plugin.json` (untrusted input). */
export function checkManifest(value: unknown): ManifestCheck {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return { ok: false, error: 'plugin.json must be an object' };
  }
  const raw = value as Record<string, unknown>;
  const id = typeof raw['id'] === 'string' && ID.test(raw['id']) ? raw['id'] : null;
  if (id === null) {
    return { ok: false, error: 'id: 2–40 lower-case letters, digits and dashes' };
  }
  const name = text(raw['name'], 80);
  if (name === null) {
    return { ok: false, error: 'name is missing' };
  }
  const version = text(raw['version'], 40) ?? '0.0.0';
  const description = text(raw['description'], 500) ?? '';
  const author = text(raw['author'], 120) ?? '';
  const main = raw['main'] === undefined ? 'main.js' : raw['main'];
  if (typeof main !== 'string' || !SCRIPT.test(main)) {
    return { ok: false, error: 'main must name a .js file in the plugin folder' };
  }
  const apiVersion = raw['apiVersion'] ?? PLUGIN_API_VERSION;
  if (apiVersion !== PLUGIN_API_VERSION) {
    const asked = typeof apiVersion === 'number' ? String(apiVersion) : JSON.stringify(apiVersion);
    return {
      ok: false,
      error: `apiVersion ${asked} is not supported (this version: ${String(PLUGIN_API_VERSION)})`,
    };
  }
  const permissions: PluginPermission[] = [];
  const asked = raw['permissions'] ?? [];
  if (!Array.isArray(asked)) {
    return { ok: false, error: 'permissions must be a list' };
  }
  for (const permission of asked as unknown[]) {
    if (permission !== 'read' && permission !== 'edit') {
      return { ok: false, error: `unknown permission ${JSON.stringify(permission)}` };
    }
    if (!permissions.includes(permission)) {
      permissions.push(permission);
    }
  }
  const commands: PluginCommand[] = [];
  const listed = raw['commands'];
  if (!Array.isArray(listed) || listed.length === 0 || listed.length > 50) {
    return { ok: false, error: 'commands: 1 to 50 commands' };
  }
  for (const entry of listed) {
    const command = entry as Record<string, unknown> | null;
    const commandId =
      typeof command?.['id'] === 'string' && /^[A-Za-z0-9_-]{1,40}$/u.test(command['id'])
        ? command['id']
        : null;
    const title = text(command?.['title'], 120);
    if (commandId === null || title === null) {
      return { ok: false, error: 'every command needs an id and a title' };
    }
    if (commands.some((c) => c.id === commandId)) {
      return { ok: false, error: `command ${commandId} is listed twice` };
    }
    commands.push({ id: commandId, title });
  }
  return {
    ok: true,
    manifest: { id, name, version, description, author, main, permissions, commands, apiVersion },
  };
}

/** Events of running plugins for the user interface. */
export type PluginEvent =
  | { readonly type: 'notify'; readonly plugin: string; readonly text: string }
  | { readonly type: 'done'; readonly plugin: string; readonly command: string }
  | {
      readonly type: 'failed';
      readonly plugin: string;
      readonly command: string;
      readonly error: string;
    };
