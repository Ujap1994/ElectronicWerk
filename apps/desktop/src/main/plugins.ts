/**
 * Plugins: installed into `<userData>/plugins/<id>/`, each run in a window
 * of its own that is never shown — sandboxed, without Node.js, in an
 * in-memory session of its own whose content security policy allows no
 * network and only the plugin's own files. The plugin sees `ewPlugin`
 * (preload/plugin.ts) and nothing else; every engine call it makes is
 * checked against its permissions here and sent over a connection of the
 * main process, so the user interface sees the changes as usual.
 */
import {
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { extname, join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';

import { BrowserWindow, ipcMain, net, session, type IpcMainEvent, type Session } from 'electron';

import { pluginMayCall } from '@shared/plugin-access';
import {
  checkManifest,
  type PluginContext,
  type PluginEvent,
  type PluginInfo,
  type PluginManifest,
} from '@shared/plugins';

import { resolveAppPath } from './urls';

export const PLUGIN_SCHEME = 'ew-plugin';
const ORIGIN = `${PLUGIN_SCHEME}://plugin`;

/** The plugin page: nothing but its script. */
const CSP = [
  "default-src 'none'",
  `script-src ${PLUGIN_SCHEME}:`,
  `img-src ${PLUGIN_SCHEME}: data:`,
  "base-uri 'none'",
  "form-action 'none'",
].join('; ');

/** Files a plugin may bring, at most this many and this large in all. */
const FILE_TYPES = new Set(['.js', '.json', '.md', '.txt', '.png', '.svg']);
const MAX_FILES = 200;
const MAX_BYTES = 5_000_000;

/** How long a plugin may take to start and to run a command. */
const START_MS = 15_000;
const RUN_MS = 5 * 60_000;
/** How long one engine call of a plugin may take. */
const CALL_MS = 120_000;

/** Calls the engine over a port of the main process. */
class EngineClient {
  private next = 1;
  private readonly pending = new Map<
    number,
    { resolve: (value: unknown) => void; reject: (error: Error) => void; timer: NodeJS.Timeout }
  >();

  constructor(private readonly port: Electron.MessagePortMain) {
    port.on('message', (message) => {
      const data = message.data as {
        id?: number;
        result?: unknown;
        error?: { message?: string };
      } | null;
      if (data === null || typeof data.id !== 'number') {
        // Engine events.
        return;
      }
      const entry = this.pending.get(data.id);
      if (entry === undefined) {
        return;
      }
      this.pending.delete(data.id);
      clearTimeout(entry.timer);
      if (data.error === undefined) {
        entry.resolve(data.result);
      } else {
        entry.reject(new Error(data.error.message ?? 'engine error'));
      }
    });
    port.on('close', () => {
      this.failAll('the engine stopped');
    });
    port.start();
  }

  call(method: string, params: unknown): Promise<unknown> {
    const id = this.next;
    this.next += 1;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`${method} took too long`));
      }, CALL_MS);
      this.pending.set(id, { resolve, reject, timer });
      this.port.postMessage({ id, method, params });
    });
  }

  private failAll(reason: string): void {
    for (const [id, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(new Error(reason));
      this.pending.delete(id);
    }
  }

  close(): void {
    this.failAll('the plugin finished');
    this.port.close();
  }
}

/** A plugin that runs right now. */
interface Run {
  readonly manifest: PluginManifest;
  readonly client: EngineClient;
  registered: ((commands: readonly string[]) => void) | null;
  finished: ((result: { ok: boolean; error?: string }) => void) | null;
}

export interface PluginManagerOptions {
  /** `<userData>/plugins`. */
  readonly directory: string;
  /** The preload script of plugin windows. */
  readonly preload: string;
  /** A connection to the engine, or `null` while it is not running. */
  readonly connectEngine: () => Electron.MessagePortMain | null;
  /** Shows plugin events in the user interface. */
  readonly onEvent: (event: PluginEvent) => void;
}

export class PluginManager {
  private readonly runs = new Map<number, Run>();
  private readonly sessions = new Set<string>();
  private readonly stateFile: string;

  constructor(private readonly options: PluginManagerOptions) {
    this.stateFile = join(options.directory, '..', 'plugins.json');
    ipcMain.on('plugin:register', (event, commands: unknown) => {
      const run = this.runs.get(event.sender.id);
      if (run?.registered !== null && run !== undefined && Array.isArray(commands)) {
        run.registered(commands.filter((c): c is string => typeof c === 'string'));
      }
    });
    ipcMain.on('plugin:result', (event, result: unknown) => {
      const run = this.runs.get(event.sender.id);
      const value = result as { ok?: unknown; error?: unknown } | null;
      run?.finished?.({
        ok: value?.ok === true,
        ...(typeof value?.error === 'string' ? { error: value.error.slice(0, 2000) } : {}),
      });
    });
    ipcMain.on('plugin:notify', (event: IpcMainEvent, text: unknown) => {
      const run = this.runs.get(event.sender.id);
      if (run !== undefined && typeof text === 'string') {
        this.options.onEvent({
          type: 'notify',
          plugin: run.manifest.name,
          text: text.slice(0, 500),
        });
      }
    });
    ipcMain.handle('plugin:call', async (event, method: unknown, params: unknown) => {
      const run = this.runs.get(event.sender.id);
      if (run === undefined) {
        throw new Error('no plugin runs here');
      }
      if (typeof method !== 'string' || !pluginMayCall(method, run.manifest.permissions)) {
        throw new Error(`${String(method)} is not allowed for this plugin`);
      }
      return run.client.call(method, params ?? {});
    });
  }

  private disabled(): Set<string> {
    try {
      const state = JSON.parse(readFileSync(this.stateFile, 'utf8')) as { disabled?: unknown };
      return new Set(
        Array.isArray(state.disabled)
          ? state.disabled.filter((id): id is string => typeof id === 'string')
          : [],
      );
    } catch {
      return new Set();
    }
  }

  private saveDisabled(disabled: Set<string>): void {
    mkdirSync(this.options.directory, { recursive: true });
    writeFileSync(
      this.stateFile,
      `${JSON.stringify({ disabled: [...disabled].sort() }, null, 2)}\n`,
    );
  }

  private manifestOf(folder: string): PluginManifest | string {
    try {
      const check = checkManifest(JSON.parse(readFileSync(join(folder, 'plugin.json'), 'utf8')));
      if (!check.ok) {
        return check.error;
      }
      if (!existsSync(join(folder, check.manifest.main))) {
        return `${check.manifest.main} is missing`;
      }
      return check.manifest;
    } catch (error) {
      return error instanceof Error ? error.message : String(error);
    }
  }

  /** The installed plugins. */
  list(): PluginInfo[] {
    if (!existsSync(this.options.directory)) {
      return [];
    }
    const disabled = this.disabled();
    const out: PluginInfo[] = [];
    for (const entry of readdirSync(this.options.directory, { withFileTypes: true })) {
      if (!entry.isDirectory()) {
        continue;
      }
      const manifest = this.manifestOf(join(this.options.directory, entry.name));
      if (typeof manifest !== 'string' && manifest.id === entry.name) {
        out.push({ manifest, enabled: !disabled.has(manifest.id) });
      }
    }
    return out.sort((a, b) => a.manifest.name.localeCompare(b.manifest.name));
  }

  /** The manifest of a plugin folder before installing it. */
  preview(folder: string): PluginManifest | string {
    return this.manifestOf(folder);
  }

  /** The files of a plugin folder to copy (regular files only). */
  private files(folder: string): string[] | string {
    const out: string[] = [];
    let bytes = 0;
    const walk = (dir: string, depth: number): string | null => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const path = join(dir, entry.name);
        if (entry.name.startsWith('.')) {
          continue;
        }
        const stat = lstatSync(path);
        if (stat.isSymbolicLink()) {
          return `${entry.name}: links are not allowed`;
        }
        if (stat.isDirectory()) {
          if (depth >= 3) {
            return 'folders nest too deep';
          }
          const error = walk(path, depth + 1);
          if (error !== null) {
            return error;
          }
          continue;
        }
        if (!FILE_TYPES.has(extname(entry.name).toLowerCase())) {
          continue;
        }
        bytes += stat.size;
        out.push(relative(folder, path));
        if (out.length > MAX_FILES || bytes > MAX_BYTES) {
          return 'the plugin is too large';
        }
      }
      return null;
    };
    const error = walk(folder, 0);
    return error ?? out;
  }

  /** Copies a plugin folder into the plugins (replacing an older version). */
  install(folder: string): PluginInfo[] | string {
    const manifest = this.manifestOf(folder);
    if (typeof manifest === 'string') {
      return manifest;
    }
    const files = this.files(folder);
    if (typeof files === 'string') {
      return files;
    }
    const target = join(this.options.directory, manifest.id);
    const temp = `${target}.installing`;
    rmSync(temp, { recursive: true, force: true });
    for (const file of files) {
      const to = join(temp, file);
      mkdirSync(join(to, '..'), { recursive: true });
      copyFileSync(join(folder, file), to);
    }
    rmSync(target, { recursive: true, force: true });
    renameSync(temp, target);
    const disabled = this.disabled();
    disabled.delete(manifest.id);
    this.saveDisabled(disabled);
    return this.list();
  }

  remove(id: string): PluginInfo[] {
    const known = this.list().some((p) => p.manifest.id === id);
    if (known) {
      rmSync(join(this.options.directory, id), { recursive: true, force: true });
      const disabled = this.disabled();
      disabled.delete(id);
      this.saveDisabled(disabled);
    }
    return this.list();
  }

  setEnabled(id: string, enabled: boolean): PluginInfo[] {
    const disabled = this.disabled();
    if (enabled) {
      disabled.delete(id);
    } else {
      disabled.add(id);
    }
    this.saveDisabled(disabled);
    return this.list();
  }

  /** The session of a plugin: its own files, no network, no permissions. */
  private sessionOf(manifest: PluginManifest): Session {
    const partition = `plugin-${manifest.id}`;
    const ses = session.fromPartition(partition);
    if (!this.sessions.has(partition)) {
      this.sessions.add(partition);
      const folder = join(this.options.directory, manifest.id);
      ses.protocol.handle(PLUGIN_SCHEME, async (request) => {
        const url = new URL(request.url);
        const headers = {
          'Content-Security-Policy': CSP,
          'X-Content-Type-Options': 'nosniff',
        };
        if (url.host !== 'plugin') {
          return new Response('Not found', { status: 404 });
        }
        if (url.pathname === '/' || url.pathname === '/index.html') {
          // Read the manifest again: the plugin may have been updated.
          const current = this.manifestOf(folder);
          const main = typeof current === 'string' ? 'main.js' : current.main;
          return new Response(
            `<!doctype html><meta charset="utf-8"><title>Plugin</title><script src="${main}"></script>`,
            { headers: { ...headers, 'Content-Type': 'text/html; charset=utf-8' } },
          );
        }
        const file = resolveAppPath(folder, url.pathname);
        if (file === null || !FILE_TYPES.has(extname(file).toLowerCase()) || !existsSync(file)) {
          return new Response('Not found', { status: 404 });
        }
        const upstream = await net.fetch(pathToFileURL(file).toString());
        const type =
          extname(file) === '.js' ? 'text/javascript' : upstream.headers.get('Content-Type');
        return new Response(upstream.body, {
          status: upstream.status,
          headers: { ...headers, 'Content-Type': type ?? 'application/octet-stream' },
        });
      });
      ses.webRequest.onBeforeRequest((details, callback) => {
        callback({ cancel: !details.url.startsWith(`${PLUGIN_SCHEME}:`) });
      });
      ses.setPermissionRequestHandler((_contents, _permission, callback) => {
        callback(false);
      });
      ses.setPermissionCheckHandler(() => false);
    }
    return ses;
  }

  /** Runs a command of a plugin; resolves when it is done. */
  async run(
    id: string,
    command: string,
    context: PluginContext,
  ): Promise<{ ok: true } | { ok: false; error: string }> {
    const plugin = this.list().find((p) => p.manifest.id === id);
    if (plugin?.enabled !== true) {
      return { ok: false, error: 'the plugin is not installed or switched off' };
    }
    const { manifest } = plugin;
    if (!manifest.commands.some((c) => c.id === command)) {
      return { ok: false, error: `the plugin has no command ${command}` };
    }
    if ([...this.runs.values()].some((r) => r.manifest.id === id)) {
      return { ok: false, error: 'the plugin is already running' };
    }
    const port = this.options.connectEngine();
    if (port === null) {
      return { ok: false, error: 'the engine is not running' };
    }
    const client = new EngineClient(port);
    const window = new BrowserWindow({
      show: false,
      width: 320,
      height: 240,
      webPreferences: {
        session: this.sessionOf(manifest),
        preload: this.options.preload,
        sandbox: true,
        contextIsolation: true,
        nodeIntegration: false,
        webSecurity: true,
        spellcheck: false,
      },
    });
    const contents = window.webContents;
    contents.setWindowOpenHandler(() => ({ action: 'deny' }));
    const run: Run = { manifest, client, registered: null, finished: null };
    this.runs.set(contents.id, run);
    const timeout = <T>(ms: number, what: string, promise: Promise<T>): Promise<T> =>
      new Promise<T>((resolve, reject) => {
        const timer = setTimeout(() => {
          reject(new Error(what));
        }, ms);
        promise.then(
          (value) => {
            clearTimeout(timer);
            resolve(value);
          },
          (error: unknown) => {
            clearTimeout(timer);
            reject(error instanceof Error ? error : new Error(String(error)));
          },
        );
      });
    const gone = new Promise<never>((_resolve, reject) => {
      contents.once('render-process-gone', () => {
        reject(new Error('the plugin stopped'));
      });
    });
    // Only raced while the plugin runs.
    gone.catch(() => undefined);
    try {
      const registered = new Promise<readonly string[]>((resolve) => {
        run.registered = resolve;
      });
      await contents.loadURL(`${ORIGIN}/index.html`);
      const commands = await timeout(
        START_MS,
        'the plugin did not register its commands (ewPlugin.register)',
        Promise.race([registered, gone]),
      );
      if (!commands.includes(command)) {
        return { ok: false, error: `the script registers no command ${command}` };
      }
      const finished = new Promise<{ ok: boolean; error?: string }>((resolve) => {
        run.finished = resolve;
      });
      contents.send('plugin:run', { command, context });
      const result = await timeout(
        RUN_MS,
        'the plugin took too long',
        Promise.race([finished, gone]),
      );
      if (result.ok) {
        this.options.onEvent({ type: 'done', plugin: manifest.name, command });
        return { ok: true };
      }
      const error = result.error ?? 'failed';
      this.options.onEvent({ type: 'failed', plugin: manifest.name, command, error });
      return { ok: false, error };
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      this.options.onEvent({ type: 'failed', plugin: manifest.name, command, error: message });
      return { ok: false, error: message };
    } finally {
      this.runs.delete(contents.id);
      client.close();
      if (!window.isDestroyed()) {
        window.destroy();
      }
    }
  }
}
