# ADR-0025: Plugins in a sandbox of their own

- **Status:** accepted
- **Date:** 2026-12-07
- **Milestone:** M24 (chosen by the maintainer: item D of the review list)

## Context

Users want commands of their own inside the app: reports, checks of house
rules, parts placed or renamed by their conventions. The engine API already
offers everything a command needs — scripts and AI agents use it from the
command line — but a plugin runs inside the desktop app, next to the user's
designs and files, and is written by someone else. It must not be able to
send a design to the internet, read or change files, or do more than the
user agreed to.

## Decision

### JavaScript, in a hidden window of its own

A plugin is a folder with `plugin.json` (id, name, version, permissions,
commands) and one script. Each run of a command opens a **hidden
`BrowserWindow`** with

- `sandbox`, `contextIsolation`, no `nodeIntegration`;
- an **in-memory session per plugin** (`plugin-<id>`): its own storage,
  no permissions, every request that is not `ew-plugin:` cancelled;
- a page served from the custom scheme `ew-plugin://plugin/` with the
  content security policy `default-src 'none'; script-src ew-plugin:` — no
  `fetch`, no WebSocket, no other origin;
- a preload that exposes only `ewPlugin.register`; the command functions
  get `api.call`, `api.notify`, `api.log` and `api.context`.

The window is destroyed when the command finishes, fails, or after five
minutes. A separate process per run costs some tens of megabytes for a
moment, which is acceptable for commands the user starts; a Web Worker in
the UI's renderer would share the app's origin and storage.

### Every engine call checked against an explicit table

The main process forwards a plugin's calls to the engine over a port of its
own (engine events reach the windows as usual, so the UI shows the
changes). Before forwarding, the method is looked up in `plugin-access.ts`,
which sorts **every** engine method into `read`, `edit` or `none`; a test
compares the table with `METHODS` in `rpc.rs`, so a new method is closed to
plugins until someone sorts it in. `none` covers everything that takes file
names or controls the project or engine: opening, saving, importing,
exporting, outputs, datasheets, the base library's installation.
Permissions are `read` and `edit` (which includes reading).

### Installed by copying, after the user saw the permissions

**Install from a folder…** shows name, description, permissions and
commands before anything is copied. Only regular files of known types
(`.js`, `.json`, `.md`, `.txt`, `.png`, `.svg`; no links, at most 200
files and 5 MB) are copied into `<userData>/plugins/<id>/`. Switched-off
plugins are listed in `<userData>/plugins.json`.

## Consequences

- Plugins cannot reach the network or files at all, even with the user's
  consent; a plugin that needs a file asks the user to use the app's own
  import or export. This keeps the permission dialog honest and simple.
- Edits by plugins are ordinary engine edits: undo, the history and the
  file format need nothing new.
- Plugins see only the open project; there is no API for the app's UI
  (panels, dialogs) yet. Messages go through `api.notify`.
- The interface is versioned (`apiVersion: 1`) so it can grow without
  breaking existing plugins.
