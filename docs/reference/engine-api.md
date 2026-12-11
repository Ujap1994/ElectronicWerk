# Engine API

Every operation of the ElectronicWerk engine is a **method** with a name and
JSON parameters. The desktop app, the [`ewerk` command-line tool](./cli) and
the automated tests all use this one API. A feature that exists in the engine
is therefore automatically scriptable.

The engine keeps **one open project** between calls. In the desktop app the
engine lives as long as the window; on the command line use
[`ewerk rpc`](./cli#ewerk-rpc) for a session.

## Request and reply

A request is a JSON object:

```json
{ "method": "project.setProperties", "params": { "revision": "B" } }
```

- `method` (string, required): the method name.
- `params` (any JSON value, optional): the parameters; `null` or omitted when
  a method takes none. Unknown fields are rejected.

The reply is either a result or an error:

```json
{ "result": { "dirty": true, "canUndo": true, "undoLabel": "set-project-properties" } }
```

```json
{ "error": { "code": "noProject", "message": "no project is open" } }
```

## Error codes

| Code              | Meaning                                                                  |
| ----------------- | ------------------------------------------------------------------------ |
| `invalidRequest`  | The request is not valid JSON or does not match the format above         |
| `methodNotFound`  | There is no method with this name                                        |
| `invalidParams`   | The parameters do not match what the method expects                      |
| `noProject`       | The method needs an open project                                         |
| `projectOpen`     | A project is already open; close it first                                |
| `unsavedChanges`  | `project.close` without `discard` while there are unsaved changes        |
| `recoveryPending` | Unsaved work from a crashed session must be recovered or discarded first |
| `conflict`        | The edit does not fit the current state (for example a duplicate id)     |
| `notFound`        | A file, document or object does not exist                                |
| `alreadyExists`   | The target folder exists and is not empty                                |
| `ioError`         | A file could not be read or written                                      |
| `formatError`     | A file is not a valid ElectronicWerk file                                |
| `newerFormat`     | A file was written by a newer ElectronicWerk                             |
| `changedOnDisk`   | `project.save`: another program changed files this save would write      |
| `internal`        | An unexpected internal error                                             |

The desktop app adds `hostError` (the engine process reported an exception),
`disconnected` (the engine restarted while a request was pending) and
`timeout`.

## Events

After every call, the engine reports what happened. The desktop app pushes
these events to every window; `ewerk rpc --events` prints them.

```json
{ "type": "project", "action": "opened", "path": "/home/lab/LED Blinker/LED Blinker.ewproj" }
```

`action` is `opened`, `saved`, `closed`, `recovered` or `recoveryDiscarded`.

```json
{
  "type": "changed",
  "changeSet": {
    "seq": 7,
    "cause": "commit",
    "label": "rename-document",
    "changes": [{ "doc": "…", "op": "props" }],
    "truncated": false,
    "history": { "dirty": true, "canUndo": true, "canRedo": false, "undoLabel": "rename-document", … }
  }
}
```

- `cause`: `commit`, `undo`, `redo` or `recover`.
- `changes`: one entry per changed object: `op` (`insert`, `update`,
  `delete`, `props`, `addDocument`, `removeDocument`, `project`), the document
  `doc`, the object `id` and `type`, and the new `object` for inserts and
  updates. Views use this to update without reloading.
- `truncated`: `true` if the change set was too large to list (more than
  1,000 changes); views reload instead.

```json
{ "type": "assembly", "board": "…", "placed": ["C1", "R1"], "completed": 0 }
```

The progress of the [assembly assistant](#assembly) changed (after
`assembly.mark` and `assembly.reset`): the board id, the placed designators
and the number of finished boards. It is no design change and has no undo
step.

## Design

The `design.*` methods are made for scripts, the command line and AI agents.
They address what a designer names instead of object ids and nanometres:

- parts by **designator** (`R1`), **pins** as `designator.pin` with the pin
  number or name (`R1.2`, `U1.VCC`; `U1.RST` also finds KiCad's overlined
  `~{RST}`), sheets and boards by **name**, nets by **name**;
- lengths in **millimetres** (`[x, y]`, y up) and angles in **degrees**
  (counter-clockwise).

Every call that changes the design is **one undo step** and returns `seq` and
`history` like other edits. They need an open project, except
`design.presets`.

### `design.components` / `design.nets`

`design.components` → `{"components": [{"designator", "value", "symbol",
"footprint", "sheet", "properties", "flags", "pins": [{"number", "name",
"net"}]}]}`, sorted by
designator (all units of a part together). `design.nets` → `{"nets": [{"name",
"named", "pins": ["R1.2", …]}]}`. Local nets carry the sheet path (`/LED_A`).

### `design.place`

```json
{ "symbol": "R", "value": "330", "footprint": "0805", "at": [50.8, 120], "rotation": 90 }
```

Places a symbol: `symbol` (project library, or base library by full name such
as `Device:R`, which is copied into the project library with its default
footprint) or `component` (a component of the project library). Optional:
`designator` (default: the next free one), `value`, `footprint`, `sheet`
(name or id, default: the top sheet), `at` (default: a free place on the
sheet), `rotation`, `mirror`, `unit`. The position is snapped to the sheet
grid. Returns `{"designator", "value", "symbol", "footprint", "sheet", "at",
"id", "pins": [{"number", "name"}]}` (`place-symbol`).

A `footprint` is a footprint of the project library, a footprint wizard
preset (`0805`, `SOIC-8`, `pin header 1x04 2.54 mm`; `preset:0805` makes it
explicit) generated into the project library, or a base library footprint.

### `design.set`

`{"designator", "value"?, "footprint"?, "rename"?, "properties"?: {"MPN":
"…"}, "flags"?: {"dnp"?, "excludeFromBom"?, "excludeFromBoard"?}}` changes a
part on every sheet and unit; an empty property text removes the property,
an empty footprint takes the footprint away (`edit-part`).

`design.setMany` `{"parts": [{…as design.set…}, …]}` changes several parts
in one undo step (`edit-parts`); the parts table of the desktop app uses it.

### `design.gates` / `design.swapGates` / `design.swapPins`

Pin and gate swapping on the board, with the schematic following in the
same undo step. Every call takes the part as `"designator"` or as
`"footprint"` (its object id on the board), and `"board"?`.

- `design.gates` → `{"designator", "units", "swappable": [{"units": [1, 2],
"names": ["A", "B"]}]}`: the pairs of placed units with the same pins.
- `design.swapGates` `{"units": [1, 2]}` (`swap-gates`): the two placed units
  swap their unit numbers; on the board, the pad of each pin takes the net of
  the same pin of the other unit, and the link and net names follow as the
  board update would bring them.
- `design.swapPins` `{"pins": ["5", "6"]}` or `{"padIndexes": [4, 5]}`
  (`swap-pins`): the two pads swap their nets; in the schematic the labels,
  power ports and no-connect flags at the two pin ends change places, turned
  with the pins. A pin with a wire at its end is refused: give it a net label.

Afterwards `design.updateBoard` finds nothing to change.

### `design.connect` / `design.noConnect`

`{"net": "LED_A", "pins": ["R1.2", "D1.A"], "style"?: "auto" | "label" |
"global" | "power"}` draws a 2.54 mm wire from each pin, away from the body,
and puts a net label at its end: `auto` uses a local label, or a global
label when the net spans several sheets (or is global already); `power` uses
a power port (ground style for nets starting with `GND` or `VSS`). A name
shared by several pins (`U1.GND`) connects all of them. Returns
`{"net", "connected": ["R1.2", "D1.2"], "already": […], "style"}`; pins on
the net already are listed in `already`, a pin on another named net fails
with `invalidParams` (`connect-pins`).

`design.noConnect` `{"pins": [...]}` puts no-connect flags on pins →
`{"marked"}` (`add-no-connect`).

### `design.footprint` / `design.presets`

`design.footprint` `{"name"}` makes sure a footprint is in the project
library (as it is, from a wizard preset or from the base library) →
`{"footprint"}` with the name in the project (`add-footprint`).
`design.presets` lists the wizard presets: `{"footprints": ["0402", …]}`.

### `design.board`

`{"board"?}` → `{"board", "id", "outline": {"min", "max"} | null,
"copperLayers", "footprints": [{"designator", "value", "footprint", "at",
"rotation", "side", "onBoard"}], "tracks", "vias", "zones", "unrouted"}`
(`zones`: copper zones, without keep-out areas).

### `design.updateBoard`

`{"board"?}` applies every change of the schematic to the board, like
`pcb.syncApply` with all changes → `{"changes"}` (`update-board`).

### `design.placeFootprint` / `design.arrange`

`design.placeFootprint` `{"designator", "at": [x, y], "rotation"?, "side"?:
"top" | "bottom", "board"?}` moves, turns and flips a footprint to an exact
place → `{"designator", "at", "rotation", "side"}`.

`design.arrange` `{"designators"?, "ids"?, "gap"? (mm, default 2),
"board"?}` puts footprints in rows inside the board outline (default: every
unlocked footprint that is not on the board; `ids` takes footprint object
ids, as the editor's selection) → `{"placed", "noRoom"}`. Connected parts
follow each other: the part with the most pads starts, then always the one
with the most connections to those placed (a net counts less the more pads
it has, so ground and supply nets do not pull everything together). The rows
go around the footprints that are on the board already. Both are
`place-footprints`.

### `design.route`

`{"nets"?, "layers"?: ["top", "bottom"], "width"? (mm), "board"?}` routes the
unrouted connections one at a time with the walkaround router: one copper
layer per connection (the first layer in `layers` on which both ends have
copper and a path exists), 45° bends, no vias, the preferred track width of
the design rules. A net name also finds its local net (`LED_A` → `/LED_A`).
Returns `{"routed", "nets": {"/LED_A": 1}, "failed": [{"net", "from", "to"}],
"unrouted"}` (`auto-route`, one undo step for all tracks).

## Projects

### `project.templates`

Lists the templates: `id`, default `board` settings (`width`, `height`,
`layers`, `thickness` in nanometres, or `null`), `fixedSize`, `example`.

### `project.create`

| Parameter  | Type   | Meaning                                                                                                                                                                                      |
| ---------- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `path`     | string | Project folder to create (must not exist or be empty)                                                                                                                                        |
| `name`     | string | Project name                                                                                                                                                                                 |
| `template` | string | Template id (default `empty`)                                                                                                                                                                |
| `board`    | object | `width`, `height`, `layers`, `thickness` (default: template values)                                                                                                                          |
| `units`    | string | `mm`, `mil` or `inch`                                                                                                                                                                        |
| `names`    | object | Optional names for the created documents: `rootSchematic`, `library`, `rules`, `outputJob`, and `outputs` by kind (`{"bom": "Stückliste"}`). The desktop app passes them in the UI language. |

Creates the project on disk, opens it and returns the
[project snapshot](#project-snapshot).

### `project.open`

`{"path": "…"}` (folder or `.ewproj` file). Opens the project and returns the
snapshot. If unsaved work from a crashed session exists, `recovery` describes
it; call `project.recover` or `project.discardRecovery` before editing.

### `project.probe`

`{"path": "…"}`. A quick check without opening:
`{"exists", "valid", "name", "path", "manifestPath", "hasRecovery"}`.

### `project.info`

Returns the snapshot of the open project.

### `project.setProperties`

Changes project properties with a JSON merge patch: `name`, `revision`,
`description`, `variables` (`null` removes a variable), `rootSchematic`,
`settings` (`units`, `schematicGrid`, `boardGrid`, `netColors`: net name →
`#rrggbb`, `null` removes a [net colour](../guide/nets#net-colours)),
`variants` (the whole
list of [assembly variants](../guide/variants): `[{"name", "description"?,
"parts"?: {"R1": {"fitted"?, "value"?, "properties"?}}}]`). One undo step.
Returns the history state.

```json
{ "method": "project.setProperties", "params": { "variables": { "AUTHOR": "Lab", "OLD": null } } }
```

### `project.save`

`{"all": false}`. Writes changed files (every file with `all`), deletes files
of removed documents and resets the autosave journal. Returns `written`,
`deleted` (project-relative paths) and `history`.

### `project.saveAs` / `project.saveCopy`

`{"path": "…"}` (a new or empty folder outside the project). `saveAs` writes
the project there and continues working in the new folder (returns the
snapshot); `saveCopy` only writes a copy (returns its `manifestPath`). Other
files of the project folder are copied too.

### `project.archive`

`{"path": "….zip"}`. Writes a ZIP archive of the current state. Returns
`path`, `files`, `bytes`.

### `project.exportKicad`

`{"path": "…"}` → `{"folder", "project", "files", "notes"}`. Writes the open
project as a KiCad project (KiCad 8 format) into `path`, a new or empty
folder: the `.kicad_pro`, one `.kicad_sch` per sheet, the `.kicad_pcb`, the
project's own symbols and footprints with their library tables. `project`
is the path of the `.kicad_pro`, `files` the written files (relative) and
`notes` (`[{"code", "message"}]`) what KiCad cannot hold. Fails with
`invalidParams` if the folder is not empty. See
[Exporting to KiCad](../guide/export-kicad).

### `project.close`

`{"discard": false}`. Closes the project. With unsaved changes this fails with
`unsavedChanges` unless `discard` is `true`.

### `project.recover` / `project.discardRecovery`

Restores or discards the unsaved work of a crashed session (see
[Undo, autosave and recovery](../guide/undo-and-recovery)). Both return the
snapshot. `project.recover` fails with `conflict` (and changes nothing) if the
journal no longer fits the saved files.

### `project.files`

Lists the files in the project folder: `path`, `size`, `category`
(`manifest`, `document`, `generated`, `other`).

### `project.validate`

`{"path": "…"}` checks a project folder without opening it; without `path` the
open project is checked. Returns `issues` (`severity`, `code`, `message`,
`path`, `object`, `params`), `errors`, `warnings`, `documents`, `objects`.
`message` is English; `params` holds the values in it (for example
`{"name": "REVISION"}`), so clients can show a translated message for the
`code`.

### `project.resolveText`

`{"text": "${PROJECT_NAME} rev ${REVISION}", "doc": "…"}` → `{"text": "LED Blinker rev B"}`.
`doc` provides `SHEET_NAME` and `FILENAME`.

### `project.statistics`

`project.statistics` → the [design statistics](../guide/statistics) of the
open project. Lengths are in millimetres, areas in cm², `completion` is a
fraction:

```json
{
  "schematic": { "sheets": 1, "parts": 50, "pins": 297, "nets": 57, "namedNets": 57, "singlePinNets": 0 },
  "bom": { "lines": 6, "parts": 50, "dnp": 0, "withoutFootprint": 0, "withoutPartNumber": 50 },
  "boards": [
    {
      "board": "Sensor Board",
      "id": "…",
      "size": [80.0, 60.0],
      "area": 48.0,
      "copperLayers": 2,
      "thickness": 1.6,
      "footprints": { "total": 50, "top": 45, "bottom": 5, "smd": 48, "throughHole": 2, "other": 0 },
      "pads": { "total": 297, "smd": 277, "throughHole": 20 },
      "holes": { "plated": 262, "nonPlated": 0, "drills": [{ "diameter": 0.3, "plated": 242, "nonPlated": 0 }, …] },
      "vias": 242,
      "zones": 0,
      "tracks": { "segments": 600, "length": 962.2, "layers": [{ "layer": "cu.top", "length": 445.5 }, …] },
      "smallest": { "track": 0.25, "via": 0.3, "hole": 0.3 },
      "density": { "parts": 1.04, "pads": 6.19 },
      "routing": { "connections": 237, "unrouted": 2, "completion": 0.992 }
    }
  ]
}
```

`size`, `area` and `density` are `null` for a board without a closed
outline; the `smallest` values are `null` when the board has no tracks,
vias or holes. The `bom` figures are counted for the first board.

### Project snapshot

| Field                                                | Content                                                                                                                   |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| `id`, `name`, `revision`, `description`, `variables` | Project properties                                                                                                        |
| `path`, `manifestPath`                               | Project folder and project file (absolute)                                                                                |
| `rootSchematic`, `settings`                          | Top sheet and editor settings                                                                                             |
| `documents`                                          | Per document: `id`, `kind`, `name`, `path`, `dirty`, `stats` (counts, page or board size, stack-up summary, child sheets) |
| `history`                                            | `dirty`, `canUndo`, `canRedo`, `undoLabel`, `redoLabel`, `undoCount`, `redoCount`                                         |
| `needsUpgrade`                                       | Files were read in an older format and are upgraded on save                                                               |
| `recovery`                                           | `null`, or `commits`, `entries`, `modified`, `matchesFiles` of unsaved work                                               |
| `journalError`                                       | `null`, or why the autosave journal could not be written                                                                  |

## Documents

### `document.add`

`{"kind": "schematic", "name": "Power Supply", "parent": "…"}`. Adds an empty
document. With `parent` (a schematic), a sheet symbol for the new sheet is
placed on the parent: at `at` (its top-left corner) with `size`, or in the
next free slot of a 6-column grid if they are missing. Returns `id` and
`path`. One undo step.

### `document.rename`

`{"doc": "…", "name": "…"}`. One undo step.

### `document.remove`

`{"doc": "…"}`. Removes the document and the sheet symbols that place it; the
file is deleted on the next save. One undo step.

### `document.properties` / `document.setProperties`

`document.properties` returns the editable properties of a document (`name`,
`page` and `titleBlock` of a sheet, `stackup` and `origin` of a board, the
whole content of rules and output jobs) plus `docKind` and `path`.
`document.setProperties` changes them with a JSON merge patch:

```json
{
  "method": "document.setProperties",
  "params": { "doc": "…", "props": { "page": { "format": "a3" } } }
}
```

### `document.object`

`{"doc": "…", "id": "…"}`. One object of a document, with its `type`, in the
same form as `edit.apply` takes it. Unknown objects fail with `notFound`.

### `document.get`

`{"doc": "…"}`. Returns the complete document, as in its file, plus `path`.

### `document.similar`

[Select similar](../guide/selecting-and-editing#select-similar).
`{"doc", "id"}` lists the properties the object can be compared by:
`{"type": "track", "fields": [{"key": "width", "value": 250000, "length":
true}, {"key": "net", "value": "…", "text": "GND"}, …]}` — simple top-level
fields only, without ids, designators and positions; `length` marks
nanometre values, `text` gives the name of a net. With `"keys": ["layer",
"width"]` it returns `{"type", "ids"}`: every object of the same type whose
values of these keys equal the object's (the object included).

## Editing

### `edit.apply`

Applies a list of changes as **one transaction**: either all succeed or
nothing changes.

```json
{
  "method": "edit.apply",
  "params": {
    "label": "add-test-points",
    "changes": [
      { "op": "insert", "doc": "…", "object": { "type": "junction", "at": [1000000, 2000000] } },
      { "op": "patch", "doc": "…", "id": "…", "fields": { "end": [5000000, 0] } },
      { "op": "delete", "doc": "…", "id": "…" }
    ]
  }
}
```

| `op`             | Fields                                | Effect                                                            |
| ---------------- | ------------------------------------- | ----------------------------------------------------------------- |
| `insert`         | `doc`, `object`                       | Adds an object (an `id` is assigned if missing)                   |
| `update`         | `doc`, `object`                       | Replaces an object with the same `id` and `type`                  |
| `patch`          | `doc`, `id`, `fields`                 | Changes some fields (JSON merge patch; `id` and `type` are fixed) |
| `delete`         | `doc`, `id`                           | Removes an object                                                 |
| `setProps`       | `doc`, `props`                        | Changes document properties (merge patch)                         |
| `setProject`     | `props`                               | Changes project properties (merge patch)                          |
| `addDocument`    | `kind`, `name`, optional `path`, `id` | Adds an empty document                                            |
| `removeDocument` | `doc`                                 | Removes a document                                                |

Object types are `symbol`, `wire`, `bus`, `busEntry`, `junction`, `label`,
`powerPort`, `noConnect`, `sheet`, `text`, `shape` (schematics); `net`,
`footprint`, `track`, `via`, `zone`, `boardText`, `boardShape` (boards);
`symbolDef`, `footprintDef` (libraries). Their fields are described in the
[file format](./file-format). The result contains `seq`, the ids of
`inserted` objects and `history`.

### `edit.undo` / `edit.redo`

Undo or redo one transaction. Result: `applied` (`false` if there was nothing
to undo/redo), `label` and `history`.

### `edit.history`

Returns `state` (the history state), `undo` and `redo` (labels, next step
first) and `bytes` (memory used by the history).

Labels of built-in commands: `add-document`, `add-sheet`, `remove-document`,
`rename-document`, `set-document-properties`, `set-project-properties`,
`apply` (default of `edit.apply`), `recover`.

## Schematic

The schematic editor's methods. Edits work on one sheet (`doc`) and commit
one undo step with their own history label (in brackets); they return
`{"seq", "select", "changes", "history"}`: the sequence number of the change
set (`null` if nothing changed, in which case no undo step is made), the ids
to select afterwards, the number of changed objects and the history state.
Coordinates are nanometres (y up); the grid starts at the top-left corner of
the page.

Every edit keeps the junctions right: a junction is added where three or more
connections meet (a wire passing through counts twice, at least one of them
ends there) and removed where it is no longer needed. Crossing wires never
get one.

### `schematic.erc`

The electrical rules check of the whole project, with the settings of the
rules document. Returns `{"issues", "errors", "warnings", "nets", "pins"}`;
each issue has `code`, `severity` (`error` or `warning`), `message`
(English), `args` (values for a translated message: `pin`, `net`, `name`,
`kind`, …), `sheet` (document id), `path` (`/`, `/Power/`), `at` and `items`
(the objects concerned). Errors come first, then by sheet and position. The
codes are listed in [Electrical rules check](../guide/erc#what-is-checked).

### `schematic.ercSettings` / `schematic.setErcSettings`

`schematic.ercSettings` returns `{"checks": [{"code", "default", "value"}],
"kinds", "defaultMatrix", "matrix", "rules"}`: the severity of every check,
the pin types in matrix order and the 12 × 12 pin type matrix (`error`,
`warning` or `ignore` per cell), with the defaults, and the rules document
that stores them.

`schematic.setErcSettings` takes `{"severities": {"code": "warning"},
"matrix": [[…]]}` and stores only what differs from the defaults
(`erc-settings`).

### `schematic.net`

`{"doc", "id"?, "pin"?: {"symbol", "index"}, "at"?}`. The net of a wire,
label or other object, of a pin (its index in the unit's pin list) or of a
point, and what belongs to it on each sheet: `{"net": "/DIS", "sheets":
{"<doc>": {"items": [ids], "pins": ["<symbol id>/pin/<n>", "<sheet
id>/sheetPin/<n>"]}}, "places": […]}`. `net` is `null` if nothing is there.

`places` lists where the net shows up, for the
[net navigator](../guide/schematic-editor#following-a-net-across-sheets):
one entry per label, power port, power symbol, sheet pin and component pin,
sorted by sheet instance (top sheet first), then names before pins. Each has
`doc`, `sheet` (the document name), `path` (`/`, `/Power/`), `kind`
(`globalLabel`, `hierarchicalLabel`, `label`, `powerPort`, `powerSymbol`,
`sheetPin` or `pin`), `id` (the object; the placed symbol for pins), `at` and
`text` (`SDA`, `Power: VIN`, `U1.5`); pins also have `designator`, `pin` and
`name`. Wires and junctions are left out.

### `schematic.netColors`

`{"doc"}` → `{"nets": [{"name", "color", "items": [ids]}]}`: the nets with a
[colour](../guide/nets#net-colours) (project setting `netColors`) that run
on this sheet, with their wires, buses, junctions, labels and power ports
there. The schematic view draws these objects in the colour; boards need no
such call, their scene carries the net of every object.

### `schematic.symbols` / `schematic.symbol`

`schematic.symbols` lists the symbols of the project libraries: `name`,
`description`, `keywords`, `prefix`, `value`, `footprint`, `power`, `units`,
`pins` and `library`, sorted by name. `schematic.symbol` (`{"name"}`) returns
one symbol definition.

`schematic.components` lists the [components](../guide/components) of the
project libraries: `name`, `description`, `keywords`, `symbol`, `footprint`,
`value`, `manufacturer`, `mpn` and `library`.

### `schematic.place`

`{"doc", "symbol", "at", "rotation"?, "mirror"?, "unit"?, "annotate"?}`.
Places a symbol (`place-symbol`). With `annotate`, it gets the next free
designator of its prefix across the project; otherwise `R?`.

With `"component": "<name>"` instead of `symbol`, the component's symbol is
placed with the component's value, footprint and fields, plus
`Manufacturer`, `MPN`, `Datasheet` and `Supplier <n>` / `Supplier <n> PN`
per supplier.

### `schematic.wire`

`{"doc", "points": [[x, y], …], "bus"?}`. A wire (or bus) through the points
(`draw-wire`). Repeated points are dropped and straight runs merged; inner
corners count as connection points.

### `schematic.add`

`{"doc", "item", "at", "rotation"?}` with `item` one of `{"kind": "label",
"label": "local" | "global" | "hierarchical", "text"}`, `{"kind":
"powerPort", "net", "style"?}`, `{"kind": "noConnect"}`, `{"kind":
"junction"}` or `{"kind": "text", "text"}` (`add-label`, `add-power-port`,
`add-no-connect`, `add-junction`, `add-text`). A junction placed this way is
kept even where it is not needed.

### `schematic.move`

`{"doc", "ids", "delta", "drag"?}` (`move`, `drag`). With `drag`, wires that
end on a connection point of a moved object follow: horizontal and vertical
wires stay straight and get a corner wire, others stretch; junctions, labels,
power ports and flags on those points move along. Wires that shrink to
nothing are removed.

### `schematic.dragInfo`

`{"doc", "ids"}`. What a drag of these objects drags along, for previews:
`{"wires": [{"id", "start", "end", "startMoves", "endMoves"}], "followers":
[ids]}`.

### `schematic.orient`

`{"doc", "ids", "orientation", "center"?}` with `orientation` `left`
(counterclockwise), `right`, `horizontal` (mirror left to right) or
`vertical` (top to bottom) (`rotate`, `mirror`). One object turns about its
anchor, several about the centre of their anchors on the grid.

### `schematic.delete`

`{"doc", "ids"}` (`delete`).

### `schematic.copy` / `schematic.paste`

`schematic.copy` (`{"doc", "ids"}`) returns `{"objects"}`, the objects as
stored. `schematic.paste` (`{"doc", "objects", "offset", "annotate"?}`,
`paste`) inserts them on any sheet with new ids, moved by `offset`; symbols
keep their designator if it is free and are numbered again otherwise
(`annotate`, default `true`) or left unannotated. Units of one copied part
stay one part.

### `schematic.annotate`

`{"sheet"?, "reset"?, "order"?, "bySheet"?}` (`annotate`). Numbers the
symbols whose designator ends in `?` (with `reset`: all of them) on all
sheets or only on `sheet`, sheet by sheet in hierarchy order and by position
(`order`: `rows` or `columns`), from 1 or (with `bySheet`) from the sheet
number × 100 + 1. Units of one part share a designator; sheets used more
than once get one per placement.

### `schematic.find` / `schematic.replace`

`schematic.find` takes `{"query", "matchCase"?, "wholeWord"?, "sheet"?}` and
returns `[{"doc", "id", "field", "text", "at"}]` with `field` one of
`designator`, `value`, `footprint`, `property:<name>`, `label`, `power`,
`text` and `sheet`. `schematic.replace` takes the same plus `"with"` and,
optionally, `"only": [{"doc", "id", "field"}]` (`replace`); labels, power
ports, sheet names and designators are never emptied.

### `schematic.syncSheetPins`

`{"doc", "id", "remove"?}` (`sync-sheet-pins`). Gives the sheet symbol `id` a
pin for every hierarchical label of its sheet that has none yet (down the
left edge, growing the symbol if needed); with `remove`, also removes pins
without a label.

### `schematic.snapToGrid`

`{"doc", "ids"?}` (`snap-to-grid`). Moves wire ends, symbols, labels,
junctions, flags, power ports, texts and sheet symbols of the sheet (or only
`ids`) to the nearest grid point.

### `schematic.netlist` / `schematic.bom`

`schematic.netlist` (`{"format": "kicad" | "csv"}`) and `schematic.bom`
return `{"text"}`: a KiCad netlist (version E), a CSV netlist
(`Net,Designator,Pin`) or the bill of materials as CSV. See
[Schematic exports](../guide/schematic-exports).

## Design blocks

[Design blocks](../guide/design-blocks) are `.ewblock` files in the block
folder: `blocks` beside the base library, `EW_BLOCKS_DIR`, or the `folder`
every method takes. `block.list` and `block.delete` need no project.

`block.list {"folder"?}` → `[{"name", "description", "file", "parts",
"designators", "layout", "footprints", "tracks", "vias"}]`, by name.

`block.save {"doc", "ids", "name", "description"?, "board"?, "folder"?}` →
the saved block as `block.list` describes it. `ids` are objects of the
schematic sheet `doc` (parts, wires, buses, junctions, labels, power ports,
no-connect flags, texts, drawings; at least one part). The block takes the
library symbols and footprints of the parts and, from `board` (default: the
project's first board), their footprints, the tracks and vias of nets only
they use, and the tracks and vias of their other nets within 1 mm of their
pads. A block of the same name is replaced.

`block.place {"name" | "file", "doc", "at"?, "board"?, "boardAt"?,
"folder"?}` (`place-block`) → `{"name", "select", "parts", "designators":
{old: new}, "library": {"added", "existing"}, "board": {"doc", "select",
"group", "footprints", "tracks", "vias", "skipped"} | null}`. `at` is where
the block's top-left corner goes on the sheet (default: a free area);
`boardAt` where the top-left footprint goes (default: 10 mm below the
board). See the [guide](../guide/design-blocks#placing-a-block) for what
happens; it is one undo step.

`block.delete {"name", "folder"?}` → `{"deleted"}`.

```json
{
  "method": "block.place",
  "params": { "name": "USB input", "doc": "…", "at": [25400000, 152400000] }
}
```

## View

The methods behind the [2D view](../guide/viewer). They only read the
project.

### `view.scene`

| Parameter  | Type   | Meaning                                                                                                                    |
| ---------- | ------ | -------------------------------------------------------------------------------------------------------------------------- |
| `doc`      | UUID   | A schematic sheet or board                                                                                                 |
| `encoding` | string | `base64` (default): `data` is the buffer in base64; `none`: `data` is `null` (metadata only)                               |
| `labels`   | object | Optional title block labels in the UI language: `file`, `size`, `date`, `revision` (default `File`, `Size`, `Date`, `Rev`) |
| `source`   | object | Optional other version of the document, as for [`compare.documents`](#comparison) (default: the open document)             |

Returns everything the view draws for the document. The metadata is JSON;
the primitives are one little-endian binary buffer (`data`). The desktop app
receives the buffer as raw bytes instead of base64.

```console
$ ewerk rpc
{"id":1,"method":"project.open","params":{"path":"LED Blinker"}}
{"id":2,"method":"view.scene","params":{"doc":"0a64e4a4-…","encoding":"none"}}
{"id":2,"result":{"kind":"pcb","name":"LED Blinker","origin":[40000000,25000000],"stats":{"objects":412,"segments":731,…},…}}
```

| Field         | Content                                                                                                                  |
| ------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `doc`, `kind` | Document id; `pcb` or `schematic`                                                                                        |
| `origin`      | Every coordinate in the buffer is relative to this point (nm), so f32 keeps full precision near the design               |
| `bounds`      | Bounding box of everything drawn `[minX, minY, maxX, maxY]` (absolute nm)                                                |
| `home`        | The area to fit on open: the board outline or the page                                                                   |
| `page`        | Page size of a sheet `[width, height]`                                                                                   |
| `grid`        | Grid spacing from the project settings                                                                                   |
| `chunk`       | Instances per culling chunk (1,024)                                                                                      |
| `font`        | Text metrics relative to the text size: `advance` per character, `linePitch`                                             |
| `layers`      | One entry per layer, in panel order (see below)                                                                          |
| `objectTypes` | Names of the object types (`track`, `via`, `footprint`, `pad`, `symbol`, `pin`, …), indexed by type code                 |
| `objects`     | Byte offsets of the object table: `types` (u8), `parents`, `children`, `nets` (u32), `boxes` (4 × f32), `ids` (16 bytes) |
| `nets`        | Net names, indexed by net number                                                                                         |
| `stats`       | Counts of objects and primitives, and the buffer size `bytes`                                                            |
| `data`        | The buffer (base64) or `null`                                                                                            |

A layer has a `key` (`cu.top`, `silk.bottom`, `holes`, `sch.wires`, …), a
`group`, a `side`, an optional stack-up `name`, its draw order `z` in the top
view and whether it is `visible` by default. Its primitives are sections of
the buffer with `offset`, `count` and the byte offset of their `chunks`
(bounding boxes of four f32 per 1,024 instances):

| Section    | Layout per instance (f32 unless noted)                                          |
| ---------- | ------------------------------------------------------------------------------- |
| `segments` | start x, y, end x, y, half width, object (u32)                                  |
| `arcs`     | centre x, y, radius, half width, start angle, sweep (radians), object           |
| `circles`  | centre x, y, outer radius, inner radius (0 for a disc), object                  |
| `rects`    | centre x, y, half width, half height, rotation (radians), corner radius, object |
| `mesh`     | vertices: x, y, object (u32), flags (u32; 1 = hatched); u32 triangle indices    |

`texts` lists the layer's texts as `[text, x, y, size, rotation°, hAlign,
vAlign, flags, object]`, with alignment −1/0/1 (left/centre/right,
bottom/centre/top) and flags 1 (mirrored), 2 (bold), 4 (italic). Texts use a
monospace font: each character advances `font.advance × size`, where `size` is
the cap height.

The object table lists every selectable object, including pads, pins, sheet
pins and symbol fields as children of their footprint, symbol or sheet.
Children carry the id of their parent and their index in `children`; the
value `0xFFFFFFFF` means "none" in the u32 tables. Primitives without an
object (the page and the title block) also use `0xFFFFFFFF`.

### `view.object`

`{"doc": "…", "id": "…", "child": {"kind": "pad", "index": 0}}` (`child` only
for pads, footprint texts, pins, fields and sheet pins). Returns the
properties shown in the inspector:

```json
{
  "type": "pad",
  "id": "4f0c3b2e-…",
  "title": "U8-1",
  "rows": [
    { "key": "number", "value": "1", "kind": "text" },
    { "key": "net", "value": "N00045", "kind": "net" },
    { "key": "position", "value": [15238000, 37700000], "kind": "point" },
    { "key": "size", "value": [1550000, 600000], "kind": "size" },
    { "key": "layers", "value": ["cu.top", "mask.top", "paste.top"], "kind": "layers" }
  ]
}
```

`kind` tells clients how to show the value: `text`, `length` (nm), `point`,
`size`, `angle` (degrees), `bool`, `layer`, `layers`, `net`, `enum` (a
camelCase name such as `throughHole`) or `count`. Positions of pads and pins
are absolute. An unknown object fails with `notFound`.

### `view.item`

`{"doc", "kind": "symbol" | "footprint", "name", "unit"?, "alternate"?,
"encoding"?}`. The scene of the library editor: one body of a symbol (unit,
1-based, normal or alternate) or a footprint, in the same form as
`view.scene`. Every pin, pad, graphic and text is an object of its own; its
id encodes the item: the high 64 bits are the kind (`1` pin, `2` graphic,
`3` text, `4` pad), the low 64 bits the index in its list
(`00000000-0000-0004-0000-000000000003` is pad 3). Hidden pins are drawn.

## Layout editor

The methods of the [layout editor](../guide/layout-editor). The logic lives
in the crate `ew-pcb`. Edits commit one undo step with the label in
brackets and return `{"seq", "history", …}`; `seq` is `null` when nothing
changed. Coordinates are nanometres; points are `[x, y]`.

### `pcb.drc`

`{"doc", "region"?: [x0, y0, x1, y1]}`. Runs the [design rules
check](../guide/drc). With `region`, only the items in that area (grown by
the largest clearance) are checked and the result is merged with the last
report of the board; without, the whole board is checked. Returns:

```json
{
  "findings": [
    {
      "code": "clearance",
      "severity": "error",
      "message": "Clearance 0.15 mm between track (GND) and pad U1-3 (VCC) is less than 0.2 mm (net class Default)",
      "args": {
        "a": "track (GND)",
        "b": "pad U1-3 (VCC)",
        "actual": "0.15 mm",
        "required": "0.2 mm",
        "source": "net class Default"
      },
      "at": [12000000, 8000000],
      "layer": "cu.top",
      "targets": [{ "id": "…" }, { "id": "…", "pad": 2 }],
      "key": "clearance:…/…#2:cu.top",
      "excluded": false
    }
  ],
  "counts": { "errors": 1, "warnings": 0, "excluded": 0, "unrouted": 3 },
  "airwires": [
    {
      "net": "…",
      "from": [0, 0],
      "to": [5000000, 0],
      "fromItem": { "kind": "pad", "footprint": "…", "index": 0 },
      "toItem": { "kind": "track", "id": "…" }
    }
  ],
  "ruleErrors": []
}
```

`targets` are board objects (a pad: its footprint and pad index). `key`
identifies the finding for `pcb.exclude`. `airwires` is the ratsnest.
Differences to the schematic (`missing-footprint`, `extra-footprint`,
`net-mismatch`) are part of every report, and so are the findings of the
[enclosure check](./engine-api#mechanical-check) (`mechanical-*`, with a 3D `point`)
when the board has mechanical bodies or height areas. If STEP files of the
enclosure still need a mesh, the reply names them in `tessellate`; the
desktop app makes the meshes and checks again.

### `pcb.exclude`

`{"doc", "keys": ["…"], "excluded"?: true}` (`drc-exclusions`). Accepts
findings (or reports them again with `"excluded": false`). The keys are
stored in the board.

### `pcb.ratsnest`

`{"doc"}` → `{"airwires": [...], "unrouted": 3}`: the unrouted connections
without running the checks.

### `pcb.nets`

`{"doc"}` → `{"nets": [{"id", "name", "class", "length", "tracks", "vias",
"pads", "unrouted"}]}`: the rows of the
[net inspector](../guide/nets#the-net-inspector). `class` is the net class in
effect (custom rules included), `length` the routed length of the tracks in
nanometres, `unrouted` the number of open connections. The class of a net is
changed with `edit.apply` (`patch` of the net object, field `class`).

### `pcb.fillZones` / `pcb.unfillZones`

`{"doc", "zones"?: ["…"]}` (`fill-zones` / `unfill-zones`). Fills (or
empties) all zones of the board, or the given ones. Returns `{"zones",
"areas"}`: the number of changed zones and of filled areas.

### `pcb.rules` / `pcb.setRules` / `pcb.validateRule`

`pcb.rules {"doc"?}` returns the project's design rules (`rules`: the
properties of the rules document), the DRC checks with their default and
current severity (`checks`), the nets of each net class on the board `doc`
(`nets`) and syntax errors of custom rules (`errors`).

`pcb.setRules {"props": {…}}` (`design-rules`) replaces the rules; it
creates a rules document if the project has none.

`pcb.validateRule {"condition": "A.net == 'GND'"}` → `{"ok": true}` or
`{"ok": false, "message", "position"}` (character position of the error).

### `pcb.syncPreview` / `pcb.syncApply`

`pcb.syncPreview {"doc"}` compares the schematic with the board and returns
`{"changes", "problems"}`. Each change has an `index`, a `kind` (`addNet`,
`renameNet`, `removeNet`, `addFootprint`, `removeFootprint`,
`changeFootprint`, `setDesignator`, `setValue`, `link`, `setPadNet`), its
fields and an English `description`. Problems name parts that cannot be
placed (`unannotated`, `no-footprint`, `unknown-footprint`,
`duplicate-designator`, `pin-without-pad`).

`pcb.syncApply {"doc", "changes"?: [0, 2, …]}` (`update-board`) applies the
given changes (all if missing) and returns the new footprints in `select`.

### `pcb.backPreview` / `pcb.backApply`

The same for back annotation: `setDesignator`, `setValue` and
`setFootprint` changes from the board to the schematic
(`update-schematic`).

### `pcb.crossProbe`

`{"doc", "symbols"?: ["…"], "footprints"?: ["…"]}` →
`{"footprints": ["…"], "symbols": [{"doc", "id"}]}`: the footprints of
placed symbols and the placed symbols (with their sheets) of footprints.

### `pcb.edit`

`{"doc", "op", …}`. Operations (label in brackets):

| `op`         | Parameters                | What it does                                                                                                                                                                              |
| ------------ | ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `move`       | `ids`, `offset`           | Moves objects (`move`); locked ones stay.                                                                                                                                                 |
| `rotate`     | `ids`, `angle`, `center`? | Turns objects (`rotate`) around the centre of the selection.                                                                                                                              |
| `flip`       | `ids`, `centerX`?         | Puts objects on the other side (`flip`).                                                                                                                                                  |
| `delete`     | `ids`                     | Deletes unlocked objects (`delete`).                                                                                                                                                      |
| `lock`       | `ids`, `locked`           | Locks or unlocks (`lock`).                                                                                                                                                                |
| `align`      | `ids`, `mode`             | `left`, `right`, `top`, `bottom`, `centerX`, `centerY` (`align`).                                                                                                                         |
| `distribute` | `ids`, `axis`             | `x` or `y`, equal gaps (`distribute`).                                                                                                                                                    |
| `setLayer`   | `ids`, `layer`            | Tracks to a copper layer (`set-layer`).                                                                                                                                                   |
| `setWidth`   | `ids`, `width`            | Track width (`set-width`).                                                                                                                                                                |
| `setNet`     | `ids`, `net`?             | Net of tracks, vias and zones (`set-net`).                                                                                                                                                |
| `dragTrack`  | `id`, `offset`            | Moves a straight segment sideways; its neighbours keep their directions, ends at pads, vias or branches get a 45° joiner (`drag-track`).                                                  |
| `group`      | `ids`, `name`?            | Makes footprints, tracks, vias, zones, texts and shapes one [group](../guide/selecting-and-editing#groups) (`group`); they leave the groups they were in, groups left with one member go. |
| `ungroup`    | `ids`                     | Dissolves the groups of the objects, or the groups with these ids (`ungroup`).                                                                                                            |

The reply has `select` and `changes`.

`pcb.editPreview` takes the same parameters as `pcb.edit` and changes
nothing: it returns `{"tracks": [{"layer", "width", "start", "end"}],
"hidden": [ids]}`, the tracks the edit would leave and the objects they
replace or remove. The layout editor draws a drag with it before the drag is
applied.

### `pcb.place`

`{"doc", "footprint": "SOIC-8", "at", "rotation"?, "side"?, "designator"?,
"value"?}` (`place-footprint`). Places a footprint of the project
libraries. Without a designator it gets the next free `X<n>`.

### `pcb.routeStart` / `pcb.route` / `pcb.addTracks`

`pcb.routeStart {"doc", "at", "layer"}` → `{"at", "net", "netName", "width",
"viaDiameter", "viaDrill", "microViaDiameter", "microViaDrill", "viaTypes",
"pairWidth", "pairGap", "profile"?, "impedance"?, "layerWidths"?,
"clearance", "previous"}`: where a route that begins at `at` starts (snapped
to a pad or via centre or a track end) and the sizes from the rules.
`viaTypes` lists the via types the design rules allow (`through` always,
`blind` and `buried` when blind and buried vias are allowed, `micro` when
microvias are). `previous` is the direction of the track whose end the route
starts at (`null` for pads and vias). When the net's class follows an
[impedance profile](../guide/impedance), `width`, `pairWidth` and `pairGap`
are the profile's sizes on `layer`, `profile` is its name, `impedance` what
these sizes give, and `layerWidths` (`{"cu.top": nm, …}`) the width on every
copper layer, for the segments after a layer change.

`pcb.route {"doc", "layer", "net", "width", "start", "target",
"diagonalFirst"?, "corners"?, "previous"?, "via"?, "viaLayers"?}` →
`{"points": [[x, y], …], "reached", "viaFits"?}`: the walkaround path. It
changes nothing. `corners` is `"45"` (the default: no bend sharper than
45°) or `"90"` (right angles allowed); `previous` is the direction of the
segment that ends at `start`, so the first bend is limited too. With `via`
(a diameter), `viaFits` says whether a via fits at the end: through the
board, or between the two layers of `viaLayers` (`["cu.top", "cu.in1"]`).
Pads, tracks and vias of other nets are obstacles; zone fills are not (the
zones are filled again around new copper).

With `"mode": "shove"` the route pushes the tracks of other nets aside
instead (see [push and shove](../guide/routing#push-and-shove)): it takes the
direct path when they can make room, otherwise the path around them.
`fixed` (`[{"layer", "points"}]`) and `vias` (as in `pcb.addTracks`) are the
copper already placed on this route; it pushes too. The reply then has
`shove`: `{"tracks": [{"layer", "width", "start", "end"}], "hidden": [ids]}`
(the pushed tracks and the tracks they replace), or `null` when the tracks
cannot make room.

With `"arcRadius"` (nm) the reply also has `drawn`: the path with its
corners rounded by [arcs](../guide/arc-tracks), as points along the arcs.
`lead` (`[[x, y], …]`) are the fixed points on this layer that run into
`start`, so the corner between them and the new path is rounded too.

`pcb.addTracks {"doc", "net", "width", "segments": [{"layer", "points",
"width"?}], "vias": [{"at", "diameter", "drill", "from"?, "to"?, "micro"?}]}`
(`route`) adds the tracks between consecutive points and the vias. A
segment's own `width` wins over the request's (a route through layers with
different impedance widths). `"pair": {"net", "segments"}` adds the tracks
of the other net of a differential pair in the same step. A via goes through
the board unless `from` and `to` name its first and last layer; `micro`
marks a microvia. See [Blind, buried and microvias](../guide/vias). With
`"mode": "shove"` (and `corners`, `"45"` by default) the tracks of other nets
in the way are pushed aside in the same step, as the preview of `pcb.route`
showed; if they cannot make room, the call fails and nothing changes.
`"arcRadius"` rounds the corners of the route with arcs of that radius
where the rules leave room (segments that run into each other on one layer
count as one path). `"bus": [{"net", "segments"}]` adds the other tracks of
a [bus](../guide/bus-routing) in the same step.

### `pcb.roundCorners`

`pcb.roundCorners {"doc", "ids", "scope"?, "radius"?, "sharpen"?, "apply"?}`
(`round-corners` / `sharpen-corners`) → `{"rounded", "reduced", "kept",
"sharpened", "removed", "added"}`: rounds the corners of straight, unlocked
tracks with tangent arcs of `radius` ([arc tracks](../guide/arc-tracks)).
`scope` is `selection` (the tracks `ids`, the default), `nets` (every track
of their nets) or `board`. Tracks of the same net, layer and width that meet
with no other track, via or pad at the joint are rounded as one path;
`reduced` counts corners that got a smaller radius, `kept` corners without
room for an arc. `sharpen` turns arcs back into corners. Without `apply`
only the preview: `tracks` (`[{"layer", "width", "start", "end", "mid"}]`)
and `hidden` (the tracks they replace); with `apply`, `select` lists the new
tracks.

### `pcb.fanout`

`pcb.fanout {"doc", "footprints", "style"?, "via"?, "diameter"?, "drill"?,
"width"?, "thermal"?, "apply"?}` (`fanout`) → `{"parts", "skipped",
"reasons", "tracks", "vias"}`: a short track and a via at every pad of the
footprints ([fan-out](../guide/fanout)). `style` is `auto` (dog-bones, vias
in the pad where nothing else fits), `dogBone` or `viaInPad`; `via` is
`through` or `micro`. Sizes come from the design rules of each pad's net
unless `diameter`, `drill` and `width` (nm) are given. `thermal` (default
`true`) puts a grid of vias into an exposed pad. `parts` lists per footprint
its `package` (`grid` or `perimeter`) and how many `dogBones`, `inPad` and
`thermal` vias it gets; `skipped` (`[{"designator", "pad", "reason"}]`) and
`reasons` (counts) name the pads left out (`connected`, `noRoom`, `noNet`,
`unused`, `throughHole`). Ids that are no footprint are left out. Without
`apply` only the preview (`preview`: `{"tracks", "vias"}`); with `apply`,
`select` lists the new tracks and vias.

### `pcb.routeBus`

`pcb.routeBus {"doc", "layer", "members": [{"net", "start"}], "width",
"spacing"?, "centre"?, "target", "diagonalFirst"?, "corners"?}` →
`{"centre", "tracks", "reached", "landed", "spacing"}`: a
[bus](../guide/bus-routing) of two or more tracks routed together from their
starts (and the centre line fixed so far) towards `target`. The tracks run
side by side at `spacing` (edge to edge; default: the largest clearance
between their nets), in the order of their starts, straight out of a row of
pads and onto their lanes at 45°. `tracks` holds every track in the order of
`members`. A `target` on a pad of one of the nets ends every track on the
nearest pad of its net there (`landed`). Changes nothing; put the result in
with `pcb.addTracks` and `bus`.

### `pcb.autoroute` / `pcb.autorouteStatus` / `pcb.autorouteCancel` / `pcb.autorouteDiscard` / `pcb.autorouteApply` {#pcb-autoroute}

The [built-in autorouter](../guide/autorouter).

`pcb.autoroute {"doc", "nets"?, "layers"?, "vias"?, "corners"?, "passes"?,
"ripup"?, "width"?, "wait"?}` → `{"job"}` starts a run on a copy of the
board in the background: every unrouted connection (of `nets`, names or
ids; default all) on `layers` (default all), with through vias unless
`"vias": false`, 45° bends (`"corners": "90"` allows right angles), the
sizes of the design rules (`width`, nm, for every net), and up to `passes`
rip-up passes (default 6). `ripup` takes the unlocked tracks and vias of
the nets out first. One run at a time.

`pcb.autorouteStatus {"job"}` → `{"state": "running" | "done", "progress":
{"pass", "passes", "routed", "total"}, "seconds", "result"?}`. When it is
done, `result` holds `routed`, `total`, `failed` (`[{"net", "from",
"to"}]`), `nets` (connections routed per net), `tracks`, `vias`, `removed`,
`passes`, `cancelled` and `grid` (the pitch in nm).

`pcb.autorouteCancel {"job"}` stops a run; what it routed so far can still
be applied. `pcb.autorouteDiscard {"job"}` stops it and forgets the result.
`pcb.autorouteApply {"job"}` (`auto-route`) puts the result into the board
as one step, with the zones filled again around the new copper, and selects
the new copper; it fails with `conflict` when the board changed during the
run.

With `"wait": true`, `pcb.autoroute` runs in the call itself and applies
the result at once, replying the summary.

### `pcb.impedance` / `pcb.impedanceCalc`

`pcb.impedance {"doc", "rules"?}` → `{"presets", "layers", "profiles"}`: the
[controlled impedance](../guide/impedance) view of a board.

- `presets`: the interfaces of the beginner mode, `{"id", "name",
"differential", "target", "tolerance"}` (`usb2`, `usb3`, `ethernet`,
  `hdmi`, `lvds`, `pcie`, `can`, `rf50`).
- `layers`: every copper layer from the top with its `structure`:
  `{"kind": "microstrip", "height", "epsilonR", "thickness"}`,
  `{"kind": "stripline", "above", "below", "epsilonR", "thickness"}` (lengths
  in nm) or `null` without a plane next to it.
- `profiles`: every impedance profile of the rules with its `layers`:
  `[{"layer", "layout": {"width", "gap", "impedance", "manual", "fits"}}]`.
  `manual` marks sizes set by hand, `fits` sizes within the board minimums;
  `layout` is `null` when no width reaches the target.

`rules` computes with rules that are still being edited (the `props` of
`pcb.setRules`) instead of the saved ones; nothing is saved.

`pcb.impedanceCalc {"doc", "layer", "differential"?, "width", "gap"?}` →
`{"impedance", "structure"}`: the impedance (Ω) of a track, or of a pair
with this gap, on a layer of the board. Changes nothing.

### `pcb.routePair` / `pcb.pairs`

`pcb.routePair {"doc", "layer", "net", "partner", "width", "gap", "start",
"partnerStart", "centre"?, "target", "diagonalFirst"?, "corners"?}` →
`{"centre", "points", "partner", "reached", "landed"}`: routes a
[differential pair](../guide/routing#differential-pairs) from the starts of
both nets (`start` for `net`, `partnerStart` for `partner`) towards
`target`; changes nothing. `centre` is the centre line fixed so far (empty
for a new pair; the reply's `centre` continues it). `points` and `partner`
are the full tracks of both nets from their starts. The new part is
shortened until both tracks keep every rule; `reached` tells whether it
ends at the target. A target on a pad, via or track end of either net ends
both tracks on that point and the other net's nearest one there
(`landed`).

`pcb.routeStart` with `"pair": true` adds `partner`: `{"net", "netName",
"at"}` (the other net of the pair and where it begins) or `null`. Put both
tracks into the board with `pcb.addTracks` and its `pair` field.

`pcb.pairs {"doc"}` → `{"pairs": [{"name", "positive": {"net", "name",
"length"}, "negative": {…}, "skew"}]}`: the pairs of the board, found by
their net names, with the routed track length of each net and their
difference (nm).

### `pcb.powerPads` / `pcb.powerAnalysis`

`pcb.powerPads {"doc", "net"}` → `{"pads", "suggested", "saved"}`: the pads
of a supply net for the [power distribution
analysis](../guide/power-distribution): `pads` as `{"designator", "pad",
"value", "footprint", "throughHole"}`, a `suggested` `source` (a connector,
then a regulator) and `voltage` (from the net name, `+3V3` → 3.3), and the
setting `saved` with the board (`null` if none).

`pcb.powerAnalysis {"doc", "net", "source"?: {"designator", "pad"},
"voltage"?, "loads"?: [{"designator", "pad", "current"}], "temperature"?,
"plating"?, "cell"?, "rise"?, "limit"?}` → the DC voltage drop of the net
(currents in amperes, voltages in volts, lengths in nm):

| Field                         | Content                                                                                                                     |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `loads`                       | Every load with its `current`, `voltage` and `drop` (`null` if no copper joins it to the source)                            |
| `current`, `loss`             | The current from the source and the power lost in the copper (W)                                                            |
| `maxDrop`, `maxDropPercent`   | The largest drop and its share of the source voltage                                                                        |
| `tracks`, `vias`              | `{"id", "current", "limit", "at", …}`, the most loaded first (`limit` entries, 50 by default); `limit` after IPC-2152       |
| `overloaded`                  | How many tracks and vias carry more than their limit                                                                        |
| `spots`                       | The densest zone current per layer, `{"layer", "at", "density", "limit"}` in A/mm                                           |
| `missing`                     | Load pads that are not pads of the net                                                                                      |
| `layers`, `colors`            | An SVG picture per layer, `{"layer", "name", "min", "max", "svg"}`, coloured with `colors` from its `min` to its `max` drop |
| `cell`, `nodes`, `iterations` | The zone cell size, the size of the network and the solver steps; `converged` is false if the solver stopped early          |

Missing `source`, `voltage` and `loads` come from the board's saved `power`
setting of the net; the voltage also from the net name. `temperature` is
the copper temperature (°C, 25), `plating` the via wall copper (nm, 25 µm),
`cell` the zone cell size (nm, chosen from the pours) and `rise` the
temperature rise of the limits (K, 10). The settings are the board
property `power` (`document.setProperties`), a list of `{"net", "source",
"voltage", "loads"}`.

### `pcb.lengths` / `pcb.tuneLength` / `pcb.matchLengths`

`pcb.lengths {"doc"}` → `{"nets", "pairs", "groups"}`: the
[lengths](../guide/lengths) of a board. `nets`: every net with tracks,
`{"net", "name", "length"}` (the length of its tracks in nm; vias are not
counted). `pairs`: every differential pair, `{"name", "positive",
"negative", "skew", "maxSkew", "ok"}` (`maxSkew` 0: not checked). `groups`:
every length group of the rules, `{"name", "tolerance", "longest", "nets",
"ok"}` with its nets longest first.

`pcb.tuneLength {"doc", "track", "extra" | "length", "spacing"?,
"amplitude"?, "side"?, "apply"?}` (`tune-length`) → `{"extra", "length",
"reached"}`: replaces a straight, unlocked track by meanders with 45°
corners that make its net `extra` nm longer, or `length` nm long. `spacing`
(legs centre to centre) and `amplitude` (the highest bump) default to the
track's class; `side` is `auto` (the default), `left` or `right` (seen along
the track). `reached` is false when only part fits. Without `apply` nothing
changes and the reply has the preview: `tracks` (`[{"layer", "width",
"start", "end"}]`) and `hidden` (the replaced track).

`pcb.matchLengths {"doc", "spacing"?, "amplitude"?, "side"?, "apply"?}`
(`match-lengths`) → `{"nets": [{"net", "name", "wanted", "gained",
"reached"}]}`: makes every net that breaks a length rule as long as its
partner or the longest net of its group, with meanders on its longest
straight tracks, nets one after the other. Without `apply` only the
preview (`tracks`, `hidden`).

### `pcb.channels` / `pcb.copyChannel`

`pcb.channels {"doc"}` → `[{"sheet", "name", "instances": [{"key", "name",
"parts", "designators"}]}]`: the [channels](../guide/channels) of a board,
every schematic sheet used more than once with the footprints of each use.

`pcb.copyChannel {"doc", "sheet", "from", "to"?, "routing"?, "apply"?}`
(`copy-channel`) → `{"moved", "removed", "tracks", "vias", "skipped"}`:
copies the layout of the use `from` (an instance key) to the uses `to` (all
others by default): placement, and with `routing` (on by default) the tracks
and vias between the source's parts with the target's nets, replacing the
target's own. `skipped` names the parts left as they are (another footprint,
locked). Without `apply` only the counts.

### `pcb.stitch`

`{"doc", "zone" | "tracks", "net"?, "pitch"?, "diameter"?, "drill"?,
"gap"?, "staggered"?, "remove"?, "apply"?}` (`stitch-vias`, or
`remove-stitching`) → `{"added", "removed", "vias"}`:
[stitching vias](../guide/stitching). With `zone`: a grid of vias of the
zone's net (`pitch`, 3 mm by default, `staggered` rows) where they lie in
its copper and in copper of the net on another layer. With `tracks` (ids):
a via fence of `net` along both sides (`pitch` 2 mm by default, `gap` from
the track's edge to the via's edge, the clearance by default). Vias keep
every clearance and hole distance; the size defaults to the net's class.
`remove` removes the free vias of the net (no track ends at them) in the
zone or along the tracks. The zones are filled again. Without `apply` only
the positions (`vias`).

### `pcb.teardrops`

`{"doc", "remove"?, "settings"?}` (`teardrops`, or `remove-teardrops`) →
`{"added", "removed"}`: replaces the [teardrops](../guide/teardrops) of the
board (zones with `"teardrop": true`) by new ones at every end of a
straight track in a pad or via of its net, filled at once; with `remove`
only removes them. `settings` (`pads`, `vias`, `lengthRatio` and
`widthRatio` in % of the pad size, `maxLength`, `maxWidth`, `curved`) are
used and kept in the design rules (`teardrops`); without them the rules'
settings apply.

### `pcb.placeDesignators`

`{"doc", "footprints"?, "dryRun"?}` (`place-designators`) →
`{"placed", "noRoom"}`: places the designators of the given footprints
(default: every footprint whose designator on the silkscreen is hidden)
beside the part or inside a large one, upright or turned by 90°, never on a
pad opening, a hole, a silkscreen line or text, or the board edge, and
shows them centred ([placing designators](../guide/layout-editor#placing-designators)).
`placed` counts the designators placed, `noRoom` lists the designators of
the parts without a free place; `dryRun` changes nothing.

### `pcb.widenTracks`

`{"doc", "nets"?, "dryRun"?}` (`widen-tracks`) →
`{"tracks", "length", "widened", "zones"}`: makes every track narrower than
the width of its net class (or of a custom rule's `trackWidth`, never above
a `trackWidthMax`) as wide as the clearance to the copper of other nets,
non-plated holes, the board edge and keep-out areas allows, up to that
width ([widening tracks](../guide/routing#widening-tracks)). Pours of other
nets do not count; the filled zones are filled again in the same step.
`nets` are name patterns (empty: every net); `dryRun` changes nothing.
`widened` lists `{"track", "from", "to"}` (nm), `length` is their total
length (nm), `zones` the number of zones filled again.

### `pcb.viaFits`

`{"doc", "net"?, "at", "diameter", "layers"?: [first, last]}` → `{"fits"}`:
whether a via of this diameter keeps the clearances to the copper of other
nets at `at`, on its layers only (default: through the board), and lies
inside the board. Changes nothing.

### `pcb.presets` / `pcb.applyPreset`

`pcb.presets` lists the [board presets](../guide/board-setup#presets).
`pcb.applyPreset {"doc", "preset": "standard-4l"}` (`board-preset`) sets the
stack-up of the board and the minimums and `Default` class of the rules.

### `pcb.makers`

`pcb.makers` → `[{"id", "name", "service", "url", "constraints"}]`: what the
standard service of common board makers can manufacture (JLCPCB, PCBWay,
AISLER, Eurocircuits, OSH Park), as the minimums of the design rules
(`constraints`, the same fields as in the rules). Apply them with
`pcb.setRules`; the [manufacturability checks](../guide/drc#manufacturability)
compare the board with them.

### `pcb.dxfPreview` / `pcb.importDxf`

`pcb.dxfPreview {"path", "scale"?}` → `{"layers", "units", "count", "bounds",
"skipped"}`. `pcb.importDxf {"doc", "path", "layer", "layers"?, "replace"?,
"scale"?, "origin"?, "width"?}` (`import-dxf`) imports the shapes of the
chosen DXF layers onto a board layer (`outline`, `mech.1`, …); `scale` is
nanometres per drawing unit, `origin` moves the lower left corner there.

### Logos and QR codes

[Pictures and QR codes](../guide/logos-and-qr-codes) as filled polygons on a
board layer; the polygons of one call form a group, and each call is one
undo step.

`pcb.addImage {"doc", "layer", "rows", "pixel", "center", "invert"?}`
(`add-image`): `rows` is the picture from the top, one string per row with
`#` or `1` for a set pixel and `.` or `0` for a clear one (at most 4,000,000
pixels); `pixel` the size of a pixel and `center` the middle of the picture
on the board (nanometres); `invert` draws the clear pixels. Every region of
set pixels becomes one polygon, holes are joined to it by cuts of zero width.
Returns `{"select", "shapes", "group", "width", "height"}`.

`pcb.addQrCode {"doc", "layer", "text", "size", "center", "ecc"?, "invert"?,
"quiet"?}` (`add-qr-code`): a QR code of the text, `size` wide including
`quiet` modules of border (0 to 10); `ecc` is `low`, `medium` (default),
`quartile` or `high`. `invert` draws the light modules and the border — a
dark code on a light print, as on silkscreen. Texts too long for a QR code
fail with `invalidParams`.

`pcb.qrCode {"text", "ecc"?, "invert"?, "quiet"?}` → `{"rows", "modules"}`:
the modules of the code without changing anything; it needs no project.

```json
{
  "method": "pcb.addQrCode",
  "params": {
    "doc": "…",
    "layer": "silk.top",
    "text": "https://example.com/b/42",
    "size": 9000000,
    "center": [20000000, 15000000],
    "invert": true,
    "quiet": 2
  }
}
```

Shapes on copper layers count as copper without a net: the design rules
check, the zone filler and the router keep their clearance to them.

### Dimensions and rooms

[Dimensions and leaders](../guide/dimensions) and [rooms](../guide/rooms);
each call is one undo step.

`pcb.addDimension {"doc", "kind", "start", "end", "offset"?, "layer"?,
"text"?}` (`add-dimension`) → `{"id", "select"}`: `kind` is `aligned`,
`horizontal`, `vertical`, `radial`, `diameter` or `leader`. `offset` places
the dimension line: to the left of start → end for aligned ones, up for
horizontal, right for vertical ones; beyond the circle for a radius or
diameter (`start` is the centre, `end` a point on the circle). `layer`
defaults to `user.1`. `text` may contain `{value}`; for a leader it is the
note (`start` is the tip of the arrow, `end` where the note goes).

`pcb.addRoom {"doc", "name", "outline": [[x, y], …]}` (`add-room`) →
`{"id", "select"}`: a room with a unique name.

`pcb.placeInRoom {"doc", "room", "ids", "gap"?}` (`place-in-room`) →
`{"placed", "noRoom", "select"}`: packs the unlocked footprints of `ids`
into the room in rows, in designator order, `gap` apart (default 1 mm),
below the room's name. `placed` and `noRoom` are designators; parts in
`noRoom` did not fit and stay where they were.

`pcb.roomsFromSheets {"doc", "gap"?}` (`rooms-from-sheets`) → `{"rooms":
[{"name", "id", "placed", "noRoom"}], "select"}`: one room per schematic
sheet for the parts that are neither on the board nor in a room yet; new
rooms go in a row 10 mm below the board, an existing room of the sheet's
name gets the new parts.

Custom rules use rooms with `A.inRoom('name')`; the constraint `creepage`
(nanometres) of a custom rule asks for a [creepage distance](../guide/creepage)
along the board surface, reported by `pcb.drc` with the code `creepage`.

### `pcb.exportSpecctra`

`{"doc"}` → `{"file", "text"}`: the board as a Specctra DSN file for an
external autorouter (layers, outline, keep-outs and pours, every part as
placed with its pads, nets with their net classes and vias, existing
routing; locked tracks and vias are marked _protect_). `file` is a suggested
file name. See [External autorouters](../guide/autorouter).

### `pcb.importSession`

`{"doc", "path"}` (`import-session`) → `{"tracks", "vias", "removedTracks",
"removedVias", "unknownNets", "unknownLayers"}`. Reads a Specctra session
file (SES): the routing of each net in it replaces the unlocked tracks and
vias of that net, in one undo step. Nets and layers the board does not have
are skipped and named. Fails with `invalidParams` if the file is not a
session or has no routing for the board's nets.

### `pcb.gerberPreview` / `pcb.importGerbers`

`pcb.gerberPreview {"doc", "paths": ["…"]}` → `{"files": [{"path", "name",
"kind", "function", "objects", "bounds", "layer"}]}`: what Gerber and
Excellon files hold (`kind`: `gerber` or `drill`; `function`: the X2 file
function or one guessed from the name; `bounds` in nm), with a free user
layer suggested for each.

`pcb.importGerbers {"doc", "files": [{"path", "layer"}], "origin"?,
"replace"?}` (`import-gerber`) → `{"shapes", "layers"}` draws the files as
filled areas on board layers (a reference for tracing or comparing):
dark shapes united, clear shapes cut out. `origin` moves the lower left
corner of all files there; `replace` removes the shapes already on the
target layers. See [Gerber files as a reference](../guide/gerber-reference).

## Calculators

The [calculators](../guide/calculators); they need no project and change
nothing. Lengths are nanometres, currents amperes, voltages volts,
resistances ohms, temperatures °C, times seconds and areas mm².

| Method           | Parameters (defaults)                                                                                                                                                                  | Reply                                                                                    |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `calc.eSeries`   | `value`, `series` (`E24`; `E3` … `E192`)                                                                                                                                               | `nearest`, `below`, `above`, `error` (%), `tolerance` (%)                                |
| `calc.divider`   | `vin`, `vout`, `series`, `minTotal` (1 kΩ), `maxTotal` (1 MΩ), `count` (8)                                                                                                             | `ratio`, `pairs`: `r1` (top), `r2`, `vout`, `error`, `current`, `power`                  |
| `calc.regulator` | `vref`, `vout`, `iadj` (0), `series`, `minLower` (100 Ω), `maxLower` (1 MΩ), `count`                                                                                                   | `pairs`: `upper`, `lower`, `vout`, `error`, `current` (through `lower`)                  |
| `calc.track`     | `current` or `width`, `thickness` (35 µm), `rise` (10 °C), `ambient` (25 °C), `length` (10 mm), `standard` (`ipc2152`, `ipc2221`), `placement` (`external`, `internal`; IPC-2221 only) | `current`, `width`, `area`, `resistance`, `voltageDrop`, `power`, `temperature`, `notes` |
| `calc.via`       | `drill`, `plating` (25 µm), `length` (1.6 mm), `rise`, `ambient`, `standard`                                                                                                           | `current`, `area`, `resistance`, `voltageDrop`, `power`, `notes`                         |
| `calc.fusing`    | `width` (with `thickness`) or `drill` (with `plating`), `time` (1 s), `ambient`                                                                                                        | `current`, `area`, `notes`                                                               |

Divider and regulator pairs come best first: by error, then by how near the
total resistance is to the middle of the range; pairs of the same ratio in
other decades are left out. `notes` name limits of a formula:
`riseOutsideFit` (IPC-2152 fit: 2 °C to 100 °C), `currentOutsideFit` (above
30 A, or 35 A for IPC-2221), `longPulse` (fusing current for more than
10 s). Wrong values fail with `invalidParams`.

```json
{ "method": "calc.track", "params": { "current": 2, "rise": 10 } }
```

The reply (rounded here):

```json
{
  "result": {
    "area": 0.035192,
    "current": 2.0,
    "notes": [],
    "power": 0.02075,
    "resistance": 0.005188,
    "temperature": 35.0,
    "voltageDrop": 0.010375,
    "width": 1005488.45
  }
}
```

## Output jobs

The manufacturing outputs (see [Output jobs](../guide/outputs)). An output
job is a document of kind `outputJob`; its properties (`document.properties`)
are `{"name", "directory", "outputs": [...], "panel"}` and every output is
`{"id", "name", "kind", "enabled", "source"?, "options"?}` (see the
[file format](./file-format#output-jobs)). Change outputs with
`document.setProperties {"doc", "props": {"outputs": [...]}}`. `panel` is
`null`, or the [panel](../guide/panels) the board outputs are made for
(see [the file format](./file-format#panels)); set it with
`document.setProperties {"doc", "props": {"panel": {"columns": 3, "rows": 2}}}`
(missing fields take their defaults) and remove it with `"panel": null`.

### `outputs.presets`

Lists the [presets for board makers](../guide/ordering#presets):
`[{"id", "name", "description", "outputs": [[name, kind, options], ...]}]`.
Works without an open project.

### `outputs.create`

`outputs.create {"name", "preset"?}` (`add-output-job`) adds an output job
with the outputs of a preset (default `generic`) → `{"id"}`.

### `outputs.applyPreset`

`outputs.applyPreset {"job", "preset"}` (`output-preset`) replaces the outputs
of a job with the outputs of a preset.

### `outputs.run`

`outputs.run {"job", "outputs"?, "labels"?}` generates the outputs of a job
(or only the listed output ids) and writes them into the job's folder inside
the project. `labels` translates the title block of schematic prints, as in
`view.scene`. The reply:

```json
{
  "directory": "/home/me/Projects/Blinky/outputs/generated",
  "results": [
    {
      "id": "…",
      "name": "Gerber",
      "kind": "gerber",
      "status": "done",
      "files": ["gerber/Blinky-Copper_Top.gtl", "…"]
    },
    {
      "id": "…",
      "name": "3D model",
      "kind": "step",
      "status": "done",
      "message": "1 3D models not found: ${KIPRJMOD}/3d/relay.step",
      "files": ["3d/Blinky.step"]
    }
  ],
  "files": [{ "path": "gerber/Blinky-Copper_Top.gtl", "bytes": 3712 }],
  "elapsedMs": 168
}
```

`status` is `done` (a 3D model output may add a `message` with the models
that were not found), `skipped` (switched off or not selected) or `failed`
(with `message`). Paths are relative to `directory`. The job
folder and every subfolder must lie inside the project folder.

### `outputs.bom`

`outputs.bom {"source"?, "options"?, "variant"?}` → `{"headers", "rows",
"parts", "fields"}`: the bill of materials for the given BOM options
(columns, grouping, …) without writing a file — the preview of the editor;
with `variant` as that assembly variant has it. `fields` lists
the fields that columns can show.

### `outputs.panelPreview`

`outputs.panelPreview {"settings", "board"?}` makes the panel of a board
(the first board by default) without writing files — the preview of the
panel settings. `settings` are the [panel settings](./file-format#panels)
(lengths in nanometres). The reply:

```json
{
  "size": [162.0, 136.0],
  "boards": 4,
  "warnings": [
    { "code": "fiducialsNeedRails", "message": "fiducials need rails at least 3 mm wide" }
  ],
  "svg": "<svg …>",
  "problem": null
}
```

- `size`: width and height of the panel in millimetres.
- `warnings`: what was left out or needs a check — `toolingHolesNeedRails`,
  `fiducialsNeedRails`, `tabsOnBoundingBox`.
- `svg`: a drawing of the panel (outline, top copper, top silkscreen and
  V-score lines).
- `problem`: why the board cannot be put on a panel (`noOutline`,
  `notRectangular` for V-score), with `size` and `svg` `null`. Settings out
  of range (for example 0 columns) are an `invalidParams` error.

### `outputs.files`

`outputs.files {"job"}` → `{"directory", "files"}`: the Gerber and drill files
in the job's output folder (absolute paths), for the Gerber viewer.

### `gerber.scene`

`gerber.scene {"paths", "name"?, "encoding"?}` reads Gerber and Excellon
files (absolute, or relative to the project folder) and returns a scene like
[`view.scene`](#view), one layer per file, plus `"files": [{"file",
"function"}]` (the X2 file function, or one guessed from the extension) and
`"problems": [{"file", "message"}]`. Works without an open project.

## Assembly

The [assembly assistant](../guide/assembly). The progress is kept in
`assembly.json` in the project folder (see
[the file format](./file-format#assembly-progress-assembly-json)) and saved
at once; it is not part of the documents and has no undo. `board` is a board
name or id (default: the first board).

### `assembly.plan`

`assembly.plan {"board"?, "order"?, "firstSide"?}` → the steps:

```json
{
  "board": "Sensor Board",
  "boardId": "…",
  "groups": [
    {
      "index": 0,
      "side": "top",
      "mounting": "smd",
      "value": "10k",
      "footprint": "R_0603",
      "description": "…",
      "mpn": "",
      "manufacturer": "",
      "designators": ["R1", "R3", "…"],
      "ids": ["…"],
      "count": 16,
      "placed": 2,
      "area": 4.35
    }
  ],
  "dnp": [],
  "missing": [],
  "placed": ["R1", "R3"],
  "total": 50,
  "done": 2,
  "completed": 0
}
```

- `order`: `size` (default; by footprint `area` in mm²), `value`, `count`
  or `designator`. SMD parts come before through-hole parts, and within
  each, `firstSide` (`top` or `bottom`, default `top`) before the other side.
- `ids`: the footprint ids, in the order of `designators` (to highlight
  them in a view).
- `dnp`: parts marked _do not populate_; `missing`: parts of the schematic
  without a footprint on the board. Neither is in a group.
- `completed`: finished boards of the batch.

### `assembly.mark`

`assembly.mark {"board"?, "designators", "placed"}` ticks parts off
(`placed: true`) or on again → `{"board", "placed", "completed"}`. An
unknown designator is a `notFound` error.

### `assembly.reset`

`assembly.reset {"board"?, "completed"?}` unticks every part of the board →
`{"board", "placed", "completed"}`. With `"completed": true` the build is
counted as finished first (**Board finished – next board**).

## 3D view

The 3D view and the 3D exports (see [The 3D view](../guide/view-3d) and
[3D models](../guide/export-3d)). Lengths are millimetres with z up; the
board's bottom face lies at z = 0. Matrices are 4 × 4, column-major (as
glTF and three.js store them).

### `board3d.scene`

`board3d.scene {"doc", "inner"?, "known"?}` builds the 3D board of a board
document: the laminate (outline minus holes), the copper, solder mask,
silkscreen and paste of each side, the plated walls of holes and, with
`inner: true`, the inner copper layers. The reply:

```json
{
  "board": {
    "name": "Blinky",
    "levels": { "bodyTop": 1.5558, "topCopper": 0.035, "bottomCopper": 0.035,
                "topMask": 0.01, "bottomMask": 0.01, "copperLayers": 4 },
    "colors": { "body": […], "topMask": […], "copper": […], "finish": "ENIG", … },
    "bounds": [100, 80, -0.045, 140, 110, 1.6008],
    "holes": 21,
    "warnings": []
  },
  "meshes": [
    { "key": "body", "vertices": 1520, "triangles": 1748,
      "positions": 0, "normals": 18240, "indices": 36480,
      "hash": "5f0c2a9e81d3b417", "bounds": [100, 80, 0, 140, 110, 1.5558] },
    { "key": "copper:top#9", "vertices": 2210, "triangles": 3180,
      "positions": 59184, "normals": null, "indices": 85704,
      "hash": "c41e09b7a2f65d30", "bounds": [105, 85, 1.5558, 125, 105, 1.5908] }
  ],
  "parts": [ … as in board3d.parts … ],
  "models": [ … as in board3d.resolve … ],
  "data": "…"
}
```

`meshes` names the meshes and where they lie in the binary buffer:
positions and normals as little-endian `f32` triples, indices as `u32`
triples. JSON clients get the buffer base64-encoded in `data`; the desktop
app receives it as binary next to the JSON.

The walls of the board edge (`body`) and a rigid-flex board's flexible parts
(`flex`) come as one mesh each, with normals. Everything else comes in square
tiles, about an eighth of the board's longer side: the faces and hole walls of
the laminate (`body#12`), the plated walls (`barrels#12`, with normals) and
the layers (`copper:top#9`, `mask:bottom#14`, `silk:top#3`, `paste:top#0`,
`copper:in1#5`, …). The tiles other than the plated walls have no normals
(`"normals": null`): their faces are flat, so the view shades them from their
positions. The walls of the copper share the vertices of its faces. A polygon
belongs to the tile of the middle of its box, so an edit changes only the
tiles around it; polygons larger than a tile (pours) get tiles of their own,
numbered after the regular ones. A rigid-flex board's laminate stays one
mesh (`body`).

`known` makes live updates cheap: the view sends the key and `hash` of every
mesh it shows, and each mesh whose hash is unchanged comes back with
`"reused": true` and no data in the buffer. After a part moves, only the
tiles around it travel again.

### `board3d.parts`

`board3d.parts {"doc"}` → `{"parts", "models"}`: only the parts, for live
updates while parts move (about 7 ms for 5,000 parts). Every part:

```json
{
  "id": "…",
  "designator": "U1",
  "value": "NE555",
  "footprint": "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm",
  "side": "top",
  "dnp": false,
  "matrix": [ … 16 numbers: the footprint placement … ],
  "pads": [-2.95, -2.105, 2.95, 2.105],
  "models": [
    { "path": "${KICAD10_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8_3.9x4.9mm_P1.27mm.step",
      "matrix": [ … model coordinates → board … ] }
  ]
}
```

A model's matrix applies KiCad's convention: the footprint's position and
rotation, a half turn about the footprint's y axis for parts on the bottom,
then the model's offset, its rotation by the negated angles (z, y, x) and its
scale. `pads` is the box of the pads in footprint coordinates (for parts
without a model).

### `board3d.resolve`

`board3d.resolve {"path"}` → `{"path", "file"?, "format"?, "entry"?,
"mesh"?}`: where a model path was found — a `file` on this computer
(`format` `step` or `vrml`), the base library's model `entry` with the hash
of its `mesh` in the mesh cache, both, or neither. See
[Parts and their 3D models](../guide/view-3d#parts-and-their-3d-models) for
the search order. Works without an open project (relative paths then find
nothing).

### `board3d.export`

`board3d.export {"doc", "path", "format"?, "origin"?, "includeDnp"?,
"units"?, "mechanical"?}` writes the board as a 3D model to `path`
(absolute): `format` `step` (default), `glb` or `vrml`; `origin` `drill`
(default), `center` or `absolute`; `units` (VRML) `mm` (default), `m` or
`inch`; `mechanical: true` also writes the shown
[mechanical bodies](#enclosure) (each a part of the assembly under its
name). The reply:

```json
{
  "placed": 8,
  "exact": 5,
  "faceted": 0,
  "missing": [],
  "warnings": [],
  "exactBody": true,
  "bytes": 390553,
  "path": "/Users/me/Mechanics/blinky.step"
}
```

`placed` counts the parts written with a model, `exact` the STEP files
merged as they are, `faceted` the models written from meshes, `missing` the
model paths that were not found. `exactBody` tells whether the board body
uses the exact outline and holes (else polygons).

## Enclosure

The mechanical bodies of a board's 3D assembly and the
[enclosure check](../guide/enclosure). Lengths of positions are
nanometres, other lengths millimetres; positions are board coordinates with
z measured from the board's bottom face. Edits commit one undo step with the
label in brackets and return `seq` and `history` with their reply.

### `mechanical.list`

`{"doc"}` → the bodies, sorted by name, and the minimum clearance of the
design rules (mm):

```json
{
  "bodies": [
    {
      "id": "…",
      "name": "Enclosure bottom",
      "path": "mechanical/enclosure-bottom.step",
      "file": "/Users/me/Projects/Blinky/mechanical/enclosure-bottom.step",
      "exists": true,
      "kind": "enclosure",
      "position": [120000000, 95000000, -4000000],
      "rotation": [0, 0, 0],
      "hidden": false,
      "opacity": 100,
      "check": true,
      "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 120, 95, -4, 1]
    }
  ],
  "clearance": 0.5
}
```

`kind` is `enclosure`, `lid`, `panel`, `screw`, `carrier` or `other`.
`rotation` is degrees about x, y and z, applied in that order. `matrix`
places the model (mm, column-major, as in [`board3d.parts`](./engine-api#board3d-parts)).

### `mechanical.add`

`{"doc", "file", "name"?, "kind"?, "position"?, "rotation"?}` → `{"id",
"path"}` (`add-mechanical`). `file` is an absolute path to a STEP file; it
is copied into the project's `mechanical/` folder (a file of the same name
with other contents gets a number; the same file is used again) unless it
is in the project already. Defaults: the file name, the kind guessed from
the name, the board's centre at z = 0, no rotation.

### `mechanical.update`

`{"doc", "id", "name"?, "kind"?, "position"?, "rotation"?, "hidden"?,
"opacity"?, "check"?}` changes a body (`edit-mechanical`). `opacity` is 5 to
100 (percent); `check: false` leaves the body out of the check.

### `mechanical.remove`

`{"doc", "ids"}` removes bodies (`remove-mechanical`). Their files stay in
`mechanical/`.

### `mechanical.check`

`{"doc", "clearance"?, "defaultHeight"?}` runs the enclosure check
(`clearance` in mm instead of the rules' minimum; `defaultHeight` in mm for
parts without a model and without a `Height` property, default 3):

```json
{
  "findings": [
    {
      "code": "mechanical-collision",
      "severity": "error",
      "message": "J1 collides with Enclosure lid",
      "args": { "part": "J1", "body": "Enclosure lid", "distance": "0 mm", "minimum": "0.5 mm" },
      "at": [104030000, 84000000],
      "point": [104.03, 84.0, 8.0],
      "targets": [{ "id": "…" }, { "id": "…" }],
      "key": "mechanical-collision:…/…",
      "excluded": false
    }
  ],
  "hits": [
    {
      "body": "…",
      "other": { "kind": "part", "id": "…" },
      "overlap": true,
      "distance": 0,
      "point": [104.03, 84.0, 8.0],
      "otherPoint": [104.03, 84.0, 8.0]
    }
  ],
  "errors": 1,
  "warnings": 0,
  "tessellate": [],
  "unchecked": [],
  "standIns": [],
  "milliseconds": 9
}
```

The findings have the form of the [design rules check](./engine-api#pcb-drc), with
`point` (mm) where the bodies meet. Codes: `mechanical-collision` (an
overlap), `mechanical-clearance` (closer than the minimum; `args.part` is
empty for the board itself), `mechanical-mounting` (`args.variant`:
`boss` — a boss without a hole, `hole` — a hole without a boss, `offset`,
`small`), `mechanical-opening` and `mechanical-height`. `hits` are the raw
results of the collision and clearance part (`other.kind` `board` or
`part`). `tessellate` names curved STEP files without a mesh (the app makes
them and checks again), `unchecked` the bodies that were left out for that
or because their file is missing, `standIns` the parts checked as boxes.

### `mechanical.section`

`{"doc", "z"?}` → `{"z", "polygons", "unchecked", "tessellate"}`: the
cross-section of the checked bodies with the plane `z` (mm above the
board's bottom face; default the middle of the board), united. Each polygon
is an outline followed by its holes, each a list of `[x, y]` in mm.

### `mechanical.outline`

`{"doc", "clearance"?, "apply"?}` → `{"outline", "replaced"}`
(`outline-from-enclosure`). Takes the room inside the enclosure at the board
plane (the hole of the section that contains the board's centre, else the
largest), shrinks it by `clearance` (mm; default the rules' minimum) and
replaces the board's outer outline with it; cut-outs stay. `outline` is the
new outline in mm, `replaced` the number of outline shapes removed. With
`apply: false` nothing changes and only `outline` is returned.

### `mechanical.areas`

`{"doc", "step"?, "quantum"?}` → `{"keepouts", "heights", "removed"}`
(`areas-from-enclosure`). Adds keep-out areas named _Enclosure keep-out_
where enclosure material crosses the board, and height areas named
_Height area 4.5 mm (top)_ from rays up from the top face and down from the
bottom face on a grid of `step` mm (default 1), the free heights rounded
down to `quantum` mm (default 0.5) less the minimum clearance. A height area
is a keep-out zone with `maxHeight`. Areas made by an earlier call are
replaced (`removed`). `heights` lists `{side, height}` per level.

### `mechanical.enclosure`

`{"doc", "spec"?, "margin"?}` → `{"ids", "spec"}` (`make-enclosure`).
Makes a box enclosure — bottom shell and lid as
`mechanical/enclosure-bottom.step` and `mechanical/enclosure-lid.step` — and
adds both as bodies. Without `spec` it fits the board: the outline plus
`margin` (mm, default 0.5) inside, bosses under the unplated holes of at
least 1.9 mm, the lid 2 mm above the tallest part. `spec` (mm):

```json
{
  "width": 41,
  "depth": 31,
  "height": 17,
  "wall": 2,
  "standoff": 4,
  "bosses": [[16.5, -11.5]],
  "bossDiameter": 5.4,
  "holeDiameter": 2.1,
  "opening": [-6, 7.5, 10, 4]
}
```

`height` is the room from the floor to the lid, `standoff` the height of the
bosses (where the board's bottom face rests), `bosses` the boss centres from
the middle of the box, `opening` an optional opening in the front wall
(centre x, centre z, width, height). The model's origin is the middle of the
floor's top face; the bodies are placed at the board's centre and
z = −`standoff`.

## Systems

[Systems of several boards](../guide/systems): a system document (kind
`system`) holds its boards, connections, cables, aliases and accepted
findings. Lengths are nanometres, positions board coordinates with z from a
board's bottom face. Edits commit one undo step (labels in brackets) and
return `seq` and `history` with their reply. Boards are addressed by their
id in the system (`board`), connectors as `{board, designator}`.

### `system.info`

`{"doc"}` → the system with every board as read:

```json
{
  "id": "…",
  "name": "Station",
  "boards": [
    {
      "id": "…",
      "name": "Shield",
      "source": { "kind": "project", "path": "../Shield/Shield.ewproj", "board": "Shield" },
      "quantity": 1,
      "position": [12540000, 10000000, 10080000],
      "rotation": [0, 0, 0],
      "hidden": false,
      "local": false,
      "project": "Shield",
      "root": "/Users/me/Projects/Shield",
      "loaded": true,
      "board": "Shield",
      "boardId": "…",
      "size": [60, 40],
      "connectors": 1
    }
  ],
  "links": [
    {
      "id": "…",
      "a": { "board": "…", "designator": "J1" },
      "b": { "board": "…", "designator": "P1" },
      "pairing": "position"
    }
  ],
  "cables": [
    {
      "id": "…",
      "name": "W1",
      "part": "4-wire cable",
      "length": 150000000,
      "ends": [],
      "wires": []
    }
  ],
  "aliases": [["BUTTON", "BTN"]],
  "exclusions": []
}
```

A board that cannot be read has `loaded: false` and an `error`.

### Boards

- `system.addBoard {"doc", "source", "name"?, "quantity"?, "position"?}` →
  `{"id"}` (`system-boards`). `source` is `{"kind": "local", "doc"}` for a
  board of this project or `{"kind": "project", "path", "board"?}` for
  another project (folder or `.ewproj`, absolute or relative; stored
  relative to this project).
- `system.importReference {"doc", "source", "name"?}` → `{"id", "path",
"report"}` (`system-boards`): imports a KiCad project or Eagle board as its
  own project in `systems/references/<name>/` and adds its board.
- `system.updateBoard {"doc", "id", "name"?, "quantity"?, "position"?,
"rotation"?, "hidden"?}`, `system.removeBoard {"doc", "id"}`
  (`system-boards`; removing a board removes its connections and frees its
  cable ends).
- `system.connectors {"doc", "board", "all"?}` → `{"connectors": [{designator,
footprint, value, side, pins, signals}]}` and `system.pins {"doc",
"board", "designator"}` → `{designator, footprint, value, side, pins:
[{number, net?, power, at}]}`.

### Connections and cables

- `system.addLink {"doc", "a", "b", "pairing"?}` → `{"id"}`,
  `system.updateLink {"doc", "id", "a"?, "b"?, "pairing"?}`,
  `system.removeLink {"doc", "id"}` (`system-links`). `pairing`: `number`
  (default), `mirrored` or `position`.
- `system.addCable {"doc", "name"?, "part"?, "length"?, "ends"?, "wires"?}` →
  `{"id", "ends"}`, `system.updateCable {"doc", "id", …}` (ends and wires are
  replaced as given), `system.removeCable {"doc", "id"}`,
  `system.wireCable {"doc", "cable", "from", "to", "color"?, "gauge"?}` →
  `{"wires"}` (`system-cables`). An end is `{label?, connector?: {board,
designator}, housing?}`, a wire `{from: {end, pin}, to: {end, pin},
signal?, color?, gauge?, length?}`.
- `system.stack {"doc", "link", "gap"?, "flip"?}` → `{board, position,
rotation, gap}` (`system-boards`): places the link's second board on the
  first one's connector.

### `system.check`

`{"doc"}` → the connection check across the boards and the collision check
in 3D:

```json
{
  "findings": [
    {
      "code": "system-mismatch",
      "severity": "error",
      "message": "SDA and SCL are swapped: Carrier J1 pins 5 and 6 meet Shield P1 pins 6 and 5",
      "args": {
        "variant": "swapped",
        "signalA": "SDA",
        "signalB": "SCL",
        "a": "Carrier J1",
        "b": "Shield P1",
        "pinsA": "5, 6",
        "pinsB": "6, 5"
      },
      "connection": "…",
      "pins": [{ "board": "…", "designator": "J1", "pin": "5" }],
      "key": "system-mismatch:…/swap/5/6",
      "excluded": false
    }
  ],
  "connections": [
    {
      "id": "…",
      "kind": "link",
      "name": "Carrier J1 ↔ Shield P1",
      "pairs": [{ "a": "5", "aNet": "SDA", "b": "6", "bNet": "SCL", "status": "swapped" }]
    }
  ],
  "errors": 2,
  "warnings": 1,
  "tessellate": []
}
```

Codes: `system-mismatch` (`args.variant` `pin` or `swapped`),
`system-power`, `system-missing`, `system-pins` (`count`, `unmated`),
`system-connector` (`board`, `missing`, `cable`), `system-cable` (`pin`,
`open`, `unwired`), `system-collision` and `system-clearance`. Findings
through a cable carry its name in `args.cable`. Pair statuses: `ok`,
`mismatch`, `swapped`, `power`, `missing`, `unmated`, `open`, `unused`.
`tessellate` names STEP files that still need a mesh (the desktop app makes
them and checks again).

### Signals

- `system.counterparts {"doc", "board", "net"}` → `{"counterparts": [{board,
boardName, local, designator, pin, net?}]}`: the pins on other boards a
  signal reaches through connections and cables.
- `system.renameSignal {"doc", "board", "net", "to"}` → `{"renamed",
"others"}` (`rename-signal`): renames the signal on the board and every
  board of this project it reaches (nets and schematic labels); `others`
  lists boards of other projects.
- `system.setAliases {"doc", "aliases"}` and `system.exclude {"doc", "keys",
"excluded"}` (`edit-system`).

### 3D and outputs

- `system.scene {"doc"}` builds the 3D assembly like
  [`board3d.scene`](./engine-api#board3d-scene): all shown boards' meshes in
  one buffer, their parts (models of other projects by their files) and
  their enclosures, plus `boards` with their bounds.
- `system.export {"doc", "path"}` → `{path, bytes, notes}`: the assembly as
  one STEP file.
- `system.bom {"doc"}` → `{"lines": [{kind, quantity, value, footprint,
designators, length?}]}` (`kind`: `board`, `part`, `cable`, `housing`,
  `wire`), `system.wiring {"doc", "cable"}` → `{"rows": [{number, id, from,
fromPin, to, toPin, signal, color, gauge, length}]}`.
- `system.outputs {"doc", "dir"?, "kinds"?}` → `{"files"}`: writes the
  outputs (`bom`, `connections`, `wiring`, `harness`, `step`) into `dir`
  (default `outputs/<system>/`).

## Library editor

The methods of the [library editor](../guide/library-editor). Items are
addressed by library document (`doc`), `kind` (`symbol`, `footprint` or
`component`) and `name`. Edits commit one undo step with the label in
brackets and return their reply plus `history`.

### `libedit.list`

`{"doc"}`. The items of a library: `{"name", "symbols", "footprints",
"components"}`, each sorted by name, with `name`, `description` and
`checks` (`{"errors", "warnings", "infos"}`); symbols also `units`, `pins`,
`alternate` and `power`, footprints `pads` and `models`, components
`symbol`, `footprint` and `mpn`.

### `libedit.item`

`{"doc", "kind", "name"}`. `{"def", "usage", "findings"}`: the definition in
the [file format](./file-format), where it is used (`{"placed", "board",
"symbols", "components"}`) and the check findings (see `libedit.check`).

### `libedit.create`

`{"doc", "kind", "name", "copyOf"?, "def"?, "wizard"?, "pins"?}`
(`create-library-item`). An empty item, a copy of another item of the library
(`copyOf`), a given definition (`def`), a footprint from a wizard (see
`libedit.wizard`) or a symbol drawn as a box around `pins`. Returns
`{"name"}`; a name in use fails with `conflict`.

`pins` is a list of `{"number", "name"?, "kind"?}` (`kind` as in a symbol's
pins, default `passive`; a missing name becomes the number). The box puts the
supply pins on top, ground and unconnected pins at the bottom, inputs on the
left and outputs on the right; pins of one group (`PA0`…`PA7`, `D0`…`D7`)
stay together, and bidirectional and passive groups go to the side with fewer
pins. Above 64 pins the symbol is split into units: one for the supply pins,
then units of whole groups. The part generator lays out its symbols the same
way.

```json
{
  "doc": "…",
  "kind": "symbol",
  "name": "LVL_SHIFT_2CH",
  "pins": [
    { "number": "1", "name": "VCCA", "kind": "powerIn" },
    { "number": "2", "name": "A1", "kind": "bidirectional" },
    { "number": "4", "name": "GND", "kind": "powerIn" }
  ]
}
```

### `libedit.delete`

`{"doc", "kind", "name", "force"?}` (`delete-library-item`). An item in use
fails with `conflict` unless `force` is set. Returns `{"usage"}`.

### `libedit.rename`

`{"doc", "kind", "name", "new"}` (`rename-library-item`). Renames the item and
every reference: placed symbols, board footprints, default footprints of
symbols, symbols and footprints of components. Returns `{"name",
"changes"}`.

### `libedit.setProps`

`{"doc", "kind", "name", "props"}` (`edit-library-item`). Changes the item's
own properties as a JSON merge patch: `{"description": "…",
"pinText": {"hideNumbers": true}, "properties": {"Tolerance": "1%", "Old":
null}}`. `name`, `id`, `type`, `units`, `pads`, `graphics`, `texts` and
`models` cannot be set here (`invalidParams`): use `libedit.rename` and the
edits below.

### `libedit.symbol`

`{"doc", "name", "body"?: {"unit", "alternate"}, "edit"}` (`edit-symbol`).
One edit of a symbol body (default: unit 1, normal). Returns `{"body",
"select"}`: the body to show afterwards (a new unit, the alternate body) and
the items to select (`[{"kind": "pin", "index": 3}]`). Edits (`op`):

| `op`                                       | Fields                            | Effect                                                                                        |
| ------------------------------------------ | --------------------------------- | --------------------------------------------------------------------------------------------- |
| `move`                                     | `items`, `delta`                  | Moves items                                                                                   |
| `duplicate`                                | `items`, `offset`                 | Copies items; pins get the next free numbers                                                  |
| `delete`                                   | `items`                           | Deletes items                                                                                 |
| `orient`                                   | `items`, `orientation`, `center`? | `left`/`right` turns by 90°, `horizontal`/`vertical` mirrors                                  |
| `addPin`                                   | `pin`                             | An empty number gets the next free one                                                        |
| `addPins`                                  | `pins`                            | Several pins (a pasted list), numbered likewise                                               |
| `addGraphic`                               | `graphic`                         | A line, rectangle, circle, arc, polyline or polygon                                           |
| `addText`                                  | `text`                            | A text                                                                                        |
| `updatePin`, `updateGraphic`, `updateText` | `index`, `pin`/`graphic`/`text`   | Replaces one item                                                                             |
| `setPins`                                  | `indices`, `patch`                | Sets `name`, `number`, `kind`, `shape`, `direction`, `length`, `hidden`, `at` of several pins |
| `renumber`                                 | `indices`, `start`, `step`?       | Numbers pins in the given order (`1`, `A1`)                                                   |
| `addUnit`                                  | `copy`?                           | A new unit, empty or a copy of the shown one                                                  |
| `removeUnit`                               |                                   | Removes the shown unit (not the last one)                                                     |
| `nameUnit`                                 | `name`                            | Names the shown unit                                                                          |
| `addAlternate`                             |                                   | A De Morgan body for the shown unit (a copy of the normal one)                                |
| `removeAlternate`                          |                                   | Removes it                                                                                    |

Items are `{"kind": "pin" | "graphic" | "text", "index"}`.

### `libedit.footprint`

`{"doc", "name", "edit"}` (`edit-footprint`). One edit of a footprint;
returns `{"select"}`. Besides `move`, `duplicate`, `delete`, `orient`,
`addGraphic`, `addText`, `updateGraphic`, `updateText` and `renumber`
(pads), which work as for symbols:

| `op`          | Fields                                                | Effect                                                                                                                                                                                                                           |
| ------------- | ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `addPad`      | `pad`                                                 | An empty number gets the next free one                                                                                                                                                                                           |
| `addPadArray` | `pad`, `columns`, `rows`, `pitchX`, `pitchY`, `start` | A grid of pads like `pad`, numbered row by row from `start`                                                                                                                                                                      |
| `updatePad`   | `index`, `pad`                                        | Replaces one pad                                                                                                                                                                                                                 |
| `setPads`     | `indices`, `patch`                                    | Sets `number`, `kind`, `shape`, `size`, `drill`, `layers`, `rotation`, `at`, `maskMargin`, `pasteMargin`, `stack` (the [padstack](../guide/padstacks-and-via-filling)) of several pads; a new `kind` also fixes layers and drill |
| `addModel`    | `model`                                               | A 3D model (`path`, `offset`, `rotation`, `scale`, `hidden`)                                                                                                                                                                     |
| `updateModel` | `index`, `model`                                      | Replaces one model                                                                                                                                                                                                               |
| `courtyard`   | `margin`                                              | Replaces the top courtyard by a rectangle around pads and fabrication outline                                                                                                                                                    |

Items are `{"kind": "pad" | "graphic" | "text" | "model", "index"}`.

### `libedit.check`

`{"doc", "kind"?, "name"?}`. The [library checks](../guide/library-checks) of
a whole library, one kind or one item: `[{"kind", "name", "findings"}]` for
the items with findings. A finding has `code`, `severity` (`error`,
`warning`, `info`), `message` (English), `args` (for translations) and
`target` (`{"kind": "pin" | "pad" | "unit", "unit"?, "alternate", "index"?}`).

### `libedit.wizard` / `libedit.presets`

`libedit.presets` returns the [wizard](../guide/footprint-wizard) presets:
`[{"name", "wizard"}]`. `libedit.wizard` (`{"wizard", "name"?}`) computes a
footprint without adding it: `{"name", "def", "findings"}`, with the
suggested name unless `name` is given. A wizard is one of:

```json
{ "kind": "chip", "bodyLength": 1600000, "bodyWidth": 800000, "terminal": 300000, "density": "nominal" }
{ "kind": "gullWing", "pins": 8, "quad": false, "pitch": 1270000, "leadSpan": 6000000,
  "leadLength": 835000, "leadWidth": 410000, "bodyWidth": 3900000, "bodyLength": 4900000 }
{ "kind": "noLead", "pins": 32, "quad": true, "pitch": 500000, "bodyWidth": 5000000,
  "bodyLength": 5000000, "terminalLength": 400000, "terminalWidth": 250000,
  "exposedPad": [3450000, 3450000] }
{ "kind": "bga", "rows": 8, "columns": 8, "pitch": 800000, "ball": 400000,
  "bodyWidth": 7000000, "bodyLength": 7000000 }
{ "kind": "header", "rows": 2, "pinsPerRow": 5, "pitch": 2540000, "drill": 1000000, "pad": 1700000 }
{ "kind": "sot", "pins": 5, "pitch": 950000, "leadSpan": 2800000, "leadLength": 450000,
  "leadWidth": 400000, "bodyWidth": 1600000, "bodyLength": 2900000 }
{ "kind": "tab", "leads": 3, "omitMiddle": false, "pitch": 2300000, "leadSpan": 7000000,
  "leadLength": 900000, "leadWidth": 700000, "tabWidth": 3000000, "tabLength": 1500000,
  "bodyWidth": 3500000, "bodyLength": 6500000 }
{ "kind": "dip", "pins": 8, "pitch": 2540000, "rowSpacing": 7620000, "drill": 800000,
  "pad": 1600000, "bodyWidth": 6350000, "bodyLength": 9270000 }
{ "kind": "inline", "pins": 3, "pitch": 2540000, "drill": 1100000, "pad": 1900000,
  "bodyWidth": 10000000, "bodyDepth": 4500000 }
```

`gullWing` takes an optional `"exposedPad": [w, h]` too. `density` is
`least`, `nominal` (default) or `most`; lengths are nanometres.

## Datasheets and parts

The [part generator](../guide/part-generator) (ADR-0017). `datasheet.*`
methods need no open project; paths are absolute. Page boxes are
`[x0, y0, x1, y1]` in points (1/72 inch) from the top left of the visible
page, with the page rotation applied — the coordinates of a PDF viewer at
100 %. A datasheet is read once and kept while its file is unchanged (the
three last ones).

### `datasheet.read`

`{"path"}` → `{"path", "title", "author", "subject", "encrypted", "bookmarks":
[{"title", "level", "page"?}], "pages": [{"number", "width", "height",
"scanned"}]}`. `encrypted` is true for files protected against copying
(opened with the empty password). A file that needs a password fails with
`invalidParams`. `scanned` pages are an image without text.

### `datasheet.page`

`{"path", "page"}` (1-based) → `{"number", "width", "height", "lines":
[{"text", "bbox", "size", "angle"?, "words": [{"text", "bbox", "size",
"bold"?}]}], "rules": [[x0, y0, x1, y1]], "scanned"?}`: the lines in reading
order (top to bottom; text turned by 90°, 180° or 270° has its `angle`) and
the horizontal and vertical lines drawn on the page (table rules), merged.

### `datasheet.text`

`{"path", "from"?, "to"?}` → `{"pages": [{"page", "text", "scanned"}]}`: the
text of the pages, one line per line of the page.

### `datasheet.extract`

`{"path"}` → a [part draft](./file-format#part-drafts) with the recognised
part: name (the file name helps for family datasheets), manufacturer,
description, packages with their dimensions (from dimension tables, else the
package's standard values without `source`), pins with pad numbers per
package, type and function, and `notes` (`{"code", "message", "args"}`:
`pinout`, `no-numbers`, `scanned`).

### `part.preview`

`{"draft", "package", "options"?, "model"?}` → `{"symbol", "footprint",
"component", "wizard", "warnings", "findings", "step"?}`: what
`part.generate` would make for one package of a draft. `options`:
`density` (`least`, `nominal`, `most`), `name` (symbol and component),
`footprint`, `splitAbove` (default 64; 0: one unit), `unitSize` (default
40). `warnings` are notes (`pin-no-pad`, `pad-exposed`, `pad-no-pin`);
`findings` are the [library checks](../guide/library-checks) as `{"item":
"symbol" | "footprint" | "component", "finding"}`. With `model: true` the
3D model comes as the text of a STEP file.

### `part.duplicates`

`{"draft", "package", "options"?}` → `{"matches", "related"}`: parts of the
project libraries (`{"source": "project", "library", "doc", "kind", "name",
"footprint"}`) and of the installed base library (`"source": "base"`, with
the entry `id`) whose name, value or part number is the draft's (an ordering
suffix of up to six characters allowed). `matches` have nearly the same pads
as the generated footprint (the same numbers, centres within 0.15 mm after
centring); `related` are the part in another package.

### `part.generate`

`{"draft", "package", "options"?, "doc"?, "model"?}` (`generate-part`).
Stores the symbol, footprint and component in a library of the open project
(`doc`, default the first library) as one undo step, and writes the 3D model
to `models/<footprint>.step` in the project folder (unless `model` is
`false`; the footprint refers to it). Names already in the library get a
suffix (`_2`). Returns `{"symbol", "footprint", "component", "model",
"warnings", "seq", "history"}`.

### `part.draftSave` / `part.draftLoad`

`part.draftSave` `{"draft", "path"?}` writes a draft as JSON — by default to
`parts/<name>.part.json` in the open project, else next to its datasheet —
and returns `{"path"}`. `part.draftLoad` `{"path"}` reads one back. AI
agents correct drafts in between (see [AI agents](../guide/automation#parts-from-datasheets)).

## Comparison

See [Comparing versions](../guide/compare).

### `compare.documents`

| Parameter | Type   | Meaning                                                    |
| --------- | ------ | ---------------------------------------------------------- |
| `doc`     | UUID   | A document of the open project (sheet, board or any other) |
| `base`    | object | The older version                                          |
| `target`  | object | The newer version (default `{"kind": "current"}`)          |

A version is one of:

| Version                                        | Meaning                                                         |
| ---------------------------------------------- | --------------------------------------------------------------- |
| `{"kind": "current"}`                          | The open document with its unsaved changes                      |
| `{"kind": "saved"}`                            | The document's file as last saved (empty if never saved)        |
| `{"kind": "file", "path": "…"}`                | Another file of the same kind                                   |
| `{"kind": "text", "text": "…", "label": "…"?}` | The content of a file — the desktop app passes Git revisions so |

Compares the two versions object by object (by id) and returns:

```json
{
  "base": { "kind": "text", "label": "5c3056c" },
  "target": { "kind": "current" },
  "entries": [
    {
      "status": "changed",
      "kind": "footprint",
      "id": "0a64e4a4-…",
      "label": "C3",
      "fields": ["at"],
      "bounds": [29861100, 29600000, 32361100, 32400000],
      "baseBounds": [29861100, 23600000, 32361100, 26400000]
    },
    { "status": "added", "kind": "track", "id": "…", "label": "N00041", "bounds": [ … ] }
  ],
  "properties": [],
  "counts": { "added": 14, "removed": 0, "changed": 1 }
}
```

`status` is `added`, `removed` or `changed`, in that order in the list
removed, changed, added. `kind` is the singular of the collection the
object is in (`footprint`, `track`, `via`, `zone`, `symbol`, `wire`,
`label`, `busEntry` …); `label` is its designator, name, text or net;
`fields` are the changed fields. For sheets and boards `bounds` is the area
in the newer version and `baseBounds` in the older one (nm; a changed object
has `baseBounds` only when it moved). `properties` are document fields that
changed (`name`, `stackup`, `page` …).

### `compare.files`

`{"base": "…", "target": "…"}`. Two document files of one kind compared the
same way, without a project and without areas: `{"entries", "properties",
"counts"}`. The kind comes from the extension of `target` (or `base`).

## Import

These methods read KiCad and Eagle files, Gerber files and netlists; they
never change them. See [Importing KiCad projects](../guide/import-kicad),
[Gerber files to a board](../guide/gerber-import) and
[Netlists](../guide/netlists).

### `import.kicadProbe`

`{"source": "…"}`. Checks a KiCad or Eagle project without importing it: the
`.kicad_pro` file, its schematic or board, an Eagle schematic (`.sch`) or
board (`.brd`), or a folder with exactly one project. Returns `{"name",
"folder", "project", "schematic", "board", "format"}` (`project`,
`schematic` and `board` tell which files exist; `format` is `kicad` or
`eagle`). Fails with `invalidParams` if `source` is not a project.

### `import.kicad`

| Parameter | Type   | Meaning                                                           |
| --------- | ------ | ----------------------------------------------------------------- |
| `source`  | string | The KiCad project (as for `import.kicadProbe`)                    |
| `path`    | string | Project folder to create (must not exist or be empty)             |
| `name`    | string | Project name (default: the name of the KiCad project)             |
| `names`   | object | Optional names for the created documents, as for `project.create` |

Imports the KiCad project into a new project, opens it and returns
`{"project", "report", "reportFile"}`: the [project snapshot](#project-snapshot),
the import report and the path of the Markdown report inside the project
(`kicad-import-report.md`). No project may be open.

An Eagle schematic or board as `source` is imported the same way (see
[Importing Eagle projects](../guide/import-eagle)); the report file is then
`eagle-import-report.md`.

The report:

```json
{
  "source": "/home/lab/blinky/blinky.kicad_pro",
  "versions": { "board": "20260206", "schematic": "20260306" },
  "counts": { "footprints": 8, "nets": 7, "sheets": 2, "tracks": 12 },
  "findings": [
    {
      "severity": "info",
      "code": "custom-rules",
      "message": "1 custom design rules are imported into the design rules",
      "file": "blinky.kicad_dru",
      "count": 1
    }
  ]
}
```

`severity` is `error`, `warning` or `info`, most serious first. The codes are
listed in [Report codes](../guide/import-kicad#report-codes).

### `import.gerberProbe`

`{"paths": ["…"]}`. Reads the chosen files, folders and ZIP archives
without importing them and returns every file with the role it probably
has:

```json
{
  "files": [
    {
      "id": "/home/lab/blinky.zip::gerber/F_Cu.gtl",
      "name": "F_Cu.gtl",
      "kind": "gerber",
      "function": "Copper,L1,Top",
      "role": "cu.top",
      "size": 18734
    }
  ],
  "roles": ["cu.top", "cu.in1", "…", "cu.bottom", "mask.top", "…", "ignore"],
  "name": "blinky"
}
```

`kind` is `gerber`, `drill`, `netlist` or `other`; `id` is the path, or
`archive.zip::entry` for a file in an archive. The roles are `cu.top`,
`cu.in1` …, `cu.bottom`, `mask.top|bottom`, `paste.top|bottom`,
`silk.top|bottom`, `outline`, `drill`, `netlist` and `ignore`. No project is
needed.

### `import.gerber`

| Parameter | Type   | Meaning                                                               |
| --------- | ------ | --------------------------------------------------------------------- |
| `files`   | array  | `[{"id", "role"}]`: the files of `import.gerberProbe` and their roles |
| `path`    | string | Project folder to create (must not exist or be empty)                 |
| `name`    | string | Project name                                                          |
| `names`   | object | Optional names for the created documents, as for `project.create`     |

Builds the board (see [Gerber files to a board](../guide/gerber-import)) in a
new project, opens it and returns `{"project", "summary", "reportFile"}`:
the [project snapshot](#project-snapshot), what the board holds and the
Markdown report in the project (`gerber-import-report.md`). No project may
be open; without a copper layer the call fails with `invalidParams`.

```json
{
  "layers": 4,
  "tracks": 14,
  "vias": 2,
  "pads": 22,
  "parts": 8,
  "loosePads": 0,
  "zones": 1,
  "nets": 7,
  "namedNets": 7,
  "drawings": 312,
  "holes": 4,
  "shift": [0, 0],
  "notes": [{ "code": "shorts", "args": ["1", "/CV, /OUT"] }]
}
```

`shift` is how far the board was moved so its lower left corner lies at
0, 0. Note codes: `noDrill`, `noOutline`, `emptyOutline`, `oddDraws` (count),
`shorts` (count, the nets of each short), `generatedNets` (count),
`loosePads` (count), `viaOpenings` (count), `warnings` (file, count).

### `import.library`

| Parameter  | Type   | Meaning                                                                   |
| ---------- | ------ | ------------------------------------------------------------------------- |
| `source`   | string | `.kicad_sym`, `.kicad_symdir`, `.pretty`, `.kicad_mod` or an Eagle `.lbr` |
| `doc`      | id     | Target library document (default: the first library of the project)       |
| `nickname` | string | Prefix of the names (default: the library's file name without extension)  |

Adds the symbols and footprints that the library does not have yet, as one
undoable step (`Import library`). Returns `{"symbols", "footprints",
"report", "history"}`: the numbers added, a report (with `already-in-library`
for skipped names) and the history state.

### `import.archivePreview`

| Parameter  | Type   | Meaning                                                              |
| ---------- | ------ | -------------------------------------------------------------------- |
| `path`     | string | The download: a ZIP file, `.kicad_sym`, `.kicad_mod` or STEP file    |
| `nickname` | string | Prefix of the names (default: the provider, else the file name)      |
| `doc`      | id     | Target library, to mark what it has already (default: the first one) |

Reads a part download of an [online part library](../guide/online-parts)
without changing anything. Works without an open project. The reply:

```json
{
  "file": "NE555-DEMO.zip",
  "provider": "SnapEDA",
  "nickname": "SnapEDA",
  "modelFolder": "3d/SnapEDA",
  "symbols": [
    {
      "name": "SnapEDA:NE555-DEMO",
      "description": "…",
      "footprint": "SnapEDA:SOIC127P600X175-8N",
      "pins": 8,
      "exists": false
    }
  ],
  "footprints": [
    {
      "name": "SnapEDA:SOIC127P600X175-8N",
      "description": "…",
      "pins": 8,
      "exists": false,
      "models": ["${KIPRJMOD}/3d/SnapEDA/NE555-DEMO.step"],
      "duplicate": { "id": 412, "name": "Demo:SOIC-8", "class": "exact" }
    }
  ],
  "models": [{ "file": "NE555-DEMO.step", "bytes": 1960, "used": true }],
  "problems": []
}
```

`provider` is `SnapEDA`, `UltraLibrarian` or `null`. `duplicate` is the base
library's best match: `exact`, `pads` or `near` for footprints, `exact` or
`pins` for symbols. A ZIP may not unpack outside its folder, have more than
2,000 entries or more than 512 MB.

### `import.archive`

| Parameter    | Type     | Meaning                                                          |
| ------------ | -------- | ---------------------------------------------------------------- |
| `path`       | string   | The download                                                     |
| `nickname`   | string   | Prefix of the names                                              |
| `doc`        | id       | Target library (default: the first library of the project)       |
| `useLibrary` | string[] | Downloaded footprints to replace by their base library duplicate |

Imports the download as one undoable step (`Import part download`): the
symbols and footprints the library does not have yet, the used 3D models
copied into the project folder. Returns `{"symbols", "footprints",
"models", "replaced", "skipped", "nickname", "problems", "history"}`.

### `import.netlist`

| Parameter | Type    | Meaning                                                        |
| --------- | ------- | -------------------------------------------------------------- |
| `source`  | string  | KiCad `.net`, KiCad XML or CSV netlist                         |
| `doc`     | id      | The board (default: the first board of the project)            |
| `apply`   | boolean | Apply the netlist to the board (default `false`: only compare) |

Returns:

| Field               | Meaning                                                                                                             |
| ------------------- | ------------------------------------------------------------------------------------------------------------------- |
| `format`            | `kicad`, `xml` or `csv`                                                                                             |
| `nets`              | Nets in the netlist                                                                                                 |
| `components`        | Components in the netlist                                                                                           |
| `comparison`        | `nets` and `nodes` (connected nets and their pins), `matchingNets`, `sameNames`, `missingComponents`, `differences` |
| `changedPads`       | Pads that applying the netlist changes                                                                              |
| `newNets`           | Nets that applying the netlist creates                                                                              |
| `missingFootprints` | Components of the netlist without a footprint on the board                                                          |
| `extraFootprints`   | Footprints on the board that the netlist does not mention                                                           |
| `applied`           | `true` if the netlist was applied (one undoable step, `Import netlist`)                                             |

Each entry of `differences` is `{"reference", "pin", "expected", "actual",
"unconnected"}`: the net of the pin in the netlist and on the board (`null`
if none), and whether the netlist leaves the pin unconnected while the board
connects it.

## Library

The [base library](../guide/library) lives in its own folder: `EW_LIBRARY_DIR`
if set (the desktop app sets it to `<userData>/library`), otherwise
`<config>/ElectronicWerk/library`. Methods other than `library.status`,
`library.open`, `library.detect` and `library.build` fail with `notFound`
until a library is installed.

### `library.status`

Returns `{"dir", "installed", "building", "status"}`. `building` is
`{"stage", "done", "total"}` while a build runs (stages `symbols`,
`footprints`, `models`, `index`), else `null`. `status` describes the index:
`path`, `format`, `sources` (`name`, `version`, `license`, `url`), `counts`
and `visible` entries per kind (`symbol`, `footprint`, `model`), `groups` per
class (`exact`, `near`, `alias`), `pending` near groups, `meshes`, `bytes`
and the `release` the index was downloaded from.

### `library.open`

`{"dir": "…"}`. Uses another library folder (closes the current index).

### `library.detect`

Lists KiCad installations of this computer with libraries: `[{"path",
"symbols", "footprints", "models"}]`.

### `library.build`

| Parameter | Type    | Meaning                                                                                                                                                                                                            |
| --------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `sources` | array   | Sources, highest priority first: `{"kicad"}` (an installation or a folder with the library repositories) and/or `{"symbols", "footprints", "models", "meshes"}`, plus optional `name`, `version`, `license`, `url` |
| `license` | string  | License text, written as `LICENSE.md`                                                                                                                                                                              |
| `wait`    | boolean | Build within the request (scripts). Default: build in the background                                                                                                                                               |

A background build returns `{"started": true}` at once and reports through
events (see below); searches keep using the old index until the new one is
ready. With `wait`, the result is `{"status", "problems"}`. Review decisions
are kept.

### `library.search`

| Parameter                  | Type     | Meaning                                                                                         |
| -------------------------- | -------- | ----------------------------------------------------------------------------------------------- |
| `text`                     | string   | Search text (empty: browse by library and name)                                                 |
| `kind`                     | string   | `symbol`, `footprint` or `model`                                                                |
| `libraries`                | string[] | Only these libraries                                                                            |
| `mounting`                 | string   | Footprints: `smd`, `tht` or `other`                                                             |
| `withModel`                | boolean  | Footprints with a 3D model only                                                                 |
| `duplicates`               | boolean  | Entries in a duplicate group only                                                               |
| `includeMerged`            | boolean  | Also entries merged into another one                                                            |
| `category`                 | string   | Only symbols of a part category and below it (`passive/resistor`, `ic/mcu/ST`; `*`: every part) |
| `names`                    | string[] | Only these entries as `library:name`, in this order (favourites, recently used parts)           |
| `pinsMin`, `pinsMax`       | number   | Parts with at least / at most this many pins                                                    |
| `package`                  | string   | Parts whose package contains the text                                                           |
| `partMounting`             | string   | Parts whose package is `smd` or `tht`                                                           |
| `voltageMin`, `voltageMax` | number   | Parts whose description names a voltage in the range (V)                                        |
| `currentMin`, `currentMax` | number   | Parts whose description names a current in the range (A)                                        |
| `offset`, `limit`          | number   | Paging (`limit` at most 500)                                                                    |

An entry named exactly like the search text comes first. Returns `{"total", "items", "elapsedMs"}`. Each item: `id`, `kind`,
`library`, `name`, `description`, `value`, `package`, `pins`, `mounting`,
`mergedInto` (the id of the entry it is merged into, or `null`) and `groups`
(the number of duplicate groups it belongs to).

### `library.facets`

`{"kind": "footprint"}`. The libraries of a kind with their number of
visible entries: `[{"library", "count"}]`.

### `library.get`

`{"id": 42}`. Everything about an entry: the search fields plus `keywords`,
`mpn`, `manufacturer`, `datasheet`, `params`, `units`, `size` (mm), `model`
(the model key of a footprint, `Library/Name`), `modelId`, `file`,
`sourceFile` (the STEP file on this computer, if known), `mesh` (the GLB
content hash of a model), `aliases` (merged entries), `duplicateGroups`,
`source` and `definition` (the full symbol or footprint in the
[file format](./file-format)).

### `library.preview`

`{"id": 42, "unit": 1, "plain"?: true}`. The 2D scene of a symbol (one unit)
or footprint, in the same form as `view.scene` (the desktop app receives the
buffer separately); `plain` leaves out the texts of a footprint (`REF**`, the
value), as the part catalog shows it. 3D models have no 2D preview
(`invalidParams`).

### `library.groups`

| Parameter         | Type   | Meaning                                 |
| ----------------- | ------ | --------------------------------------- |
| `kind`            | string | Only this kind                          |
| `class`           | string | `exact`, `near` or `alias`              |
| `decision`        | string | `merge`, `separate` or `pending`        |
| `offset`, `limit` | number | Paging (default limit 100, at most 500) |

Returns `{"total", "groups"}`; each group has `key`, `kind`, `class`,
`reason`, `decision`, `canonical` (the id of the shown entry) and `members`
(`id`, `name`), best first.

### `library.decide`

`{"key": "…", "decision": "merge", "canonical": 42}`. Records a review
decision (also in `decisions.json`) and returns the group. `canonical` sets
the shown entry. Emits a `changed` event.

### `library.report`

`{"format": "markdown"}` or JSON (default). The deduplication report as a
string.

### `library.install`

`{"file": "…", "release": "library-…", "remove": true}`. Installs a pack (see
[Building the base library](../development/library#packs)). `release` is
stored with an index pack; `remove` deletes the pack afterwards. Returns
`{"installed": {"index", "meshes"}, "status"}` and emits `changed`.

### `library.mesh`

`{"hash": "…"}`. Where the GLB file of a mesh hash is cached:
`{"path", "exists"}`.

### `library.model`

`{"path": "${KICAD9_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8….step"}`. The
base library entry of a footprint's 3D model path: `{"key", "id"}`, where
`key` is `Package_SO/SOIC-8…` (variables and extension ignored) and `id` the
model entry for `library.get`, or `null` if the model is not in the base
library (or no library is set up). The footprint editor uses it for its 3D
preview.

### `library.add`

`{"ids": [42, 43], "doc": "…", "footprints": true}`. Copies symbols and
footprints into a library of the open project (default: the first one), as
one undoable step (`add-from-library`). With `footprints` (default), the
default footprints of the symbols are copied too, if the base library has
them. Returns `{"symbols", "footprints", "skipped", "history"}`.

### `library.categories`

The categories of the [part catalog](../guide/library#the-part-catalog) in the
order of the tree, with the number of parts in each and below it:
`[{"path": "passive", "count": 525}, {"path": "passive/resistor", "count": 105}, …]`.
Microcontrollers have a third level by vendor (`ic/mcu/ST`). Power symbols
and simulation sources are no parts. The categories are computed from the
library and symbol names when the index is first asked (about 25 ms); the
index files stay as they are.

### `library.packages`

`{"id": 42}` (a symbol) → `{"fixed", "packages"}`. A symbol that names its
footprint has just that one (`fixed: true`). A basic part lists the
footprints its KiCad footprint filters allow with as many pads as it has
pins, the common packages first (`recommended`), at most 60. Each package:
`id` (0 if the library lacks the footprint), `library`, `name`, `pads`,
`mounting`, `model` (has a 3D model), `recommended`.

### `library.addPart`

`{"symbol": 42, "footprint": 77, "doc": "…"}` → `{"component", "symbol",
"added", "history"}`. Copies the symbol, the chosen footprint (default: the
symbol's own) and a component tying them together into a project library
(default: its first), as one undoable step (`add-from-library`). The
component is named after the footprint (`R_0603_1608Metric`, or
`Conn_01x04_PinHeader_1x04_P2.54mm_Vertical` when the footprint's name does
not start with the symbol's); `added` is `false` if the library already has
it. Place it with `schematic.place` and `component`.

### `library.quickPart`

`{"symbol": "R", "value": "10k", "package": "0603", "doc"?}` →
`{"component", "symbol", "footprint", "added", "history"}`. A basic part
without the base library: the starter symbol (`R`, `C`, `C_Polarized`, `L`,
`D` or `LED`, added to the project library if it is missing), the package
generated from a footprint wizard preset (see `design.presets`) and a component
`R_10k_0603` with the value, as one undoable step (`add-from-library`).
Parts that exist are used as they are (`added: false`). The symbol chooser
of the schematic offers it when the search reads like a value (`10k 0603`,
`100n`, `10uH 1206`, `LED red`).

### Library events

| Event                                                                     | When                                               |
| ------------------------------------------------------------------------- | -------------------------------------------------- |
| `{"type": "library", "action": "progress", "stage", "done", "total"}`     | During a background build (at most every 200 ms)   |
| `{"type": "library", "action": "built", "seconds", "status", "problems"}` | A background build finished; the new index is open |
| `{"type": "library", "action": "failed", "message"}`                      | A background build failed; the old index stays     |
| `{"type": "library", "action": "changed"}`                                | A decision or an installation changed the index    |

### Meshes in the desktop app

The desktop app's engine host answers two more methods itself (they are not
part of the Rust engine):

- `mesh.load` `{"hash"}` returns the cached GLB file of a mesh hash as
  `{"data"}` (bytes), or `notFound`.
- `mesh.tessellate` `{"file"}` converts an absolute STEP path to GLB in a
  worker thread (OpenCASCADE) and caches it as `meshes/step-<hash>.glb`,
  named by the first 32 hex digits of the file's SHA-256 (the engine finds
  these meshes for [GLB and VRML exports](../guide/export-3d)); returns
  `{"data", "cached"}`.
- `datasheet.file` `{"path"}` returns the bytes of an absolute PDF path as
  `{"data"}` for the datasheet view of the part generator.
- `datasheet.previewModel` `{"step"}` keeps the STEP text of a
  `part.preview` in a temporary file named by its content and returns
  `{"file"}` for `mesh.tessellate`.

## Engine

### `engine.info`

| Field     | Type    | Description                                                             |
| --------- | ------- | ----------------------------------------------------------------------- |
| `name`    | string  | Always `ElectronicWerk Engine`                                          |
| `version` | string  | Engine version, for example `0.2.0`                                     |
| `os`      | string  | Operating system the engine was built for (`windows`, `macos`, `linux`) |
| `arch`    | string  | Processor architecture (`x86_64`, `aarch64`)                            |
| `threads` | number  | Number of worker threads the engine may use                             |
| `debug`   | boolean | `true` for development builds                                           |

### `engine.methods`

Returns the names of all methods, sorted alphabetically.

### `engine.ping`

Returns `{"pong": true, "echo": <params>}`.

## Versioning

Method names and result fields are stable within a major version. New methods
and new optional fields can appear in any release; they are listed in the
[changelog](https://github.com/Ujap1994/ElectronicWerk/blob/main/CHANGELOG.md).
