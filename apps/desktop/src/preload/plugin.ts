/**
 * The preload of plugin windows (see main/plugins.ts): the only thing a
 * plugin's script sees of ElectronicWerk is `ewPlugin`.
 *
 * ```js
 * ewPlugin.register({
 *   async count(api) {
 *     const reply = await api.call('design.components', {});
 *     api.notify(`${reply.components.length} parts`);
 *   },
 * });
 * ```
 *
 * `api.call(method, params)` calls the engine (methods the plugin's
 * permissions allow), `api.notify(text)` shows a message, `api.log(text)`
 * writes to the log, `api.context` tells the shown document, the selection
 * and the language.
 */
import { contextBridge, ipcRenderer } from 'electron';

type Command = (api: unknown) => unknown;

let commands: Record<string, Command> | null = null;

contextBridge.exposeInMainWorld('ewPlugin', {
  register(definition: unknown): void {
    if (commands !== null || typeof definition !== 'object' || definition === null) {
      return;
    }
    const own: Record<string, Command> = {};
    for (const [name, value] of Object.entries(definition as Record<string, unknown>)) {
      if (typeof value === 'function') {
        own[name] = value as Command;
      }
    }
    commands = own;
    ipcRenderer.send('plugin:register', Object.keys(own));
  },
});

ipcRenderer.on('plugin:run', (_event, request: { command: string; context: unknown }) => {
  const run = commands?.[request.command];
  const api = {
    context: request.context,
    call: (method: string, params?: unknown): Promise<unknown> =>
      ipcRenderer.invoke('plugin:call', method, params ?? {}),
    notify: (text: unknown): void => {
      ipcRenderer.send('plugin:notify', String(text));
    },
    log: (text: unknown): void => {
      // eslint-disable-next-line no-console -- the plugin's own log (DevTools of the plugin window)
      console.info(`[plugin] ${String(text)}`);
    },
  };
  if (run === undefined) {
    ipcRenderer.send('plugin:result', { ok: false, error: `no command ${request.command}` });
    return;
  }
  Promise.resolve()
    .then(() => run(api))
    .then(
      () => {
        ipcRenderer.send('plugin:result', { ok: true });
      },
      (error: unknown) => {
        // Errors of `api.call` arrive as "Error invoking remote method …".
        const message = error instanceof Error ? error.message : String(error);
        ipcRenderer.send('plugin:result', {
          ok: false,
          error: message.replace(/^Error invoking remote method '[^']+': (Error: )?/u, ''),
        });
      },
    );
});
