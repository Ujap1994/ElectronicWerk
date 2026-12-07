# Plugins

Plugins add **commands** to ElectronicWerk: small JavaScript programs that
look at the open project and change it — a report of the parts, a check of
your own rules, a part placed or renamed by your conventions, numbers for
test points. They use the same [engine API](../reference/engine-api) as
[scripts and AI agents](./automation), from inside the app.

## Installing a plugin

A plugin is a folder with a `plugin.json` and a script. Open **Settings →
Plugins** and choose **Install from a folder…**. Before anything is
copied, ElectronicWerk shows what the plugin is, its commands and what it
may do:

![Installing a plugin: its description, permissions and commands](/screenshots/plugins-install.png)

| Permission                      | The plugin may                                                                                                                     |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| **reads the project**           | look at the open project: parts, nets, sheets, boards, the design rules check, lengths, the power distribution, …                  |
| **reads and edits the project** | also change the documents of the open project: place and change parts, wire, route, fill zones, … Each change is one step to undo. |

**Install** copies the plugin into your plugin folder (scripts, JSON,
text and pictures; at most 200 files and 5 MB). Installing a folder again
replaces the older version.

![The installed plugin in the settings](/screenshots/plugins-settings.png)

In the list, **On** switches a plugin's commands on and off, **Remove**
deletes it, and **Open the plugin folder** shows where plugins are kept.

## Running a command

The commands of the switched-on plugins are in the command palette
(<kbd>Ctrl</kbd>/<kbd>⌘</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>), named
**Plugin _name_: _command_**:

![The commands of a plugin in the command palette](/screenshots/plugins-palette.png)

A command works on the document of the editor you used last (the shown
sheet or board) and its selection. What it reports appears as a message;
when it fails, the message says why.

![The message of a plugin command](/screenshots/plugins-notice.png)

The plugin's changes are ordinary edits: **Undo** takes them back one by
one, and the project is saved when you save it.

## What a plugin cannot do

Every plugin runs in a **sandbox of its own** — a hidden window with its
own session, without Node.js:

- **No internet**: its content security policy allows no connection at
  all, so a plugin cannot send your design anywhere.
- **No files**: it cannot read or write files and folders. Engine methods
  that take file names — opening, saving, importing and exporting projects,
  generating outputs, datasheets, the base library's installation — are
  closed to plugins.
- **Only its permissions**: every call is checked; a plugin that only reads
  gets an error when it tries to change something.
- **Its own time**: a command that does not finish within five minutes is
  stopped.

Install only plugins you trust all the same: a plugin that may edit can
change your design.

The full list of what plugins may call is in
[`plugin-access.ts`](https://github.com/Ujap1994/ElectronicWerk/blob/main/apps/desktop/src/shared/plugin-access.ts):
every engine method is sorted into `read`, `edit` or `none`, and new methods
stay closed to plugins until they are sorted in.

## Writing a plugin

The example plugin [`examples/plugins/part-tools`](https://github.com/Ujap1994/ElectronicWerk/tree/main/examples/plugins/part-tools)
has three commands; start from a copy of it.

### `plugin.json`

```json
{
  "id": "part-tools",
  "name": "Part tools",
  "version": "1.0.0",
  "description": "A summary of the parts, …",
  "author": "Your name",
  "main": "main.js",
  "apiVersion": 1,
  "permissions": ["edit"],
  "commands": [
    { "id": "summary", "title": "Summary of the parts" },
    { "id": "mark-dnp", "title": "Mark parts with the value DNP or NC as not placed" }
  ]
}
```

| Field         | Content                                                                 |
| ------------- | ----------------------------------------------------------------------- |
| `id`          | 2–40 lower-case letters, digits and dashes; also the name of its folder |
| `name`        | Shown in the settings and the command palette                           |
| `version`     | Your version of the plugin                                              |
| `description` | One or two sentences (optional)                                         |
| `author`      | Optional                                                                |
| `main`        | The script in the plugin folder (default `main.js`)                     |
| `apiVersion`  | `1`                                                                     |
| `permissions` | `[]`, `["read"]` or `["edit"]` (editing includes reading)               |
| `commands`    | 1 to 50 commands, each with an `id` and a `title`                       |

### The script

The script registers one function per command with `ewPlugin.register`.
Each gets `api`:

| `api.…`                | What it does                                                                                                                                                               |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `call(method, params)` | Calls the engine; resolves with the result or throws with the engine's error message                                                                                       |
| `notify(text)`         | Shows a message in ElectronicWerk                                                                                                                                          |
| `log(text)`            | Writes to the plugin's log                                                                                                                                                 |
| `context`              | `{ doc, kind, selection, language }`: the document of the last used editor, its kind (`schematic`, `pcb`), the ids of its selection and the language of the user interface |

```js
ewPlugin.register({
  async summary(api) {
    const { components } = await api.call('design.components', {});
    api.notify(`${components.length} parts`);
  },

  async 'mark-dnp'(api) {
    const { components } = await api.call('design.components', {});
    const marked = components.filter((part) => /^(dnp|nc)$/i.test(part.value));
    // One undo step for all of them.
    await api.call('design.setMany', {
      parts: marked.map((part) => ({ designator: part.designator, flags: { dnp: true } })),
    });
    api.notify(`Marked: ${marked.map((part) => part.designator).join(', ')}`);
  },
});
```

The [`design.*` methods](../reference/engine-api#design) are the easiest
start: they work with designators, pin names and millimetres. A command
finishes when its function returns (or its promise resolves); an error it
throws is shown to the user.

### Trying it out

Change the script in your plugin folder (**Open the plugin folder**) and
run the command again: each run loads the script anew. To install your
working copy from somewhere else, choose **Install from a folder…** again.
