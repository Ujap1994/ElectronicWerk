# Native file format

ElectronicWerk stores projects as plain, readable JSON files. This page
describes the format, so you can read the files, review them in git, and write
tools that process them. The format is defined by the Rust types in
[`crates/ew-model`](https://github.com/Ujap1994/ElectronicWerk/tree/main/crates/ew-model)
and written by
[`crates/ew-format`](https://github.com/Ujap1994/ElectronicWerk/tree/main/crates/ew-format).

## Files

| Extension  | Content                          | Format tag                 |
| ---------- | -------------------------------- | -------------------------- |
| `.ewproj`  | Project manifest                 | `electronicwerk.project`   |
| `.ewsch`   | Schematic sheet                  | `electronicwerk.schematic` |
| `.ewpcb`   | Board                            | `electronicwerk.pcb`       |
| `.ewlib`   | Library (symbols and footprints) | `electronicwerk.library`   |
| `.ewrules` | Design rules                     | `electronicwerk.rules`     |
| `.ewout`   | Output job                       | `electronicwerk.outputJob` |
| `.ewsys`   | System of several boards         | `electronicwerk.system`    |

Every file starts with the same header:

```json
{
  "format": "electronicwerk.pcb",
  "schemaVersion": 1,
  "id": "4f0c3b2e-7f39-4d5e-9a51-0d2c8e1a9b77",
  "name": "Board",
  …
}
```

- `format` names the kind of file.
- `schemaVersion` is the version of the format. ElectronicWerk reads every
  earlier version and upgrades it on save (see [Versions](#versions-and-migrations)).
- `id` is the document id; it must match the id in the manifest.

## Conventions

| Topic         | Rule                                                                                                                                                                                                                   |
| ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Lengths       | Integer **nanometres** (1 mm = 1 000 000). No rounding errors, exact comparisons.                                                                                                                                      |
| Points, sizes | Arrays: a point is `[x, y]`, a size `[width, height]`.                                                                                                                                                                 |
| Axes          | x points right, **y points up** (as in Gerber), origin at the board or sheet origin.                                                                                                                                   |
| Angles        | Degrees, counter-clockwise, `0` to `<360`, with up to three decimals (`90`, `22.5`).                                                                                                                                   |
| Ids           | Every object has a UUID (`"id": "…"`), stable for its whole life. References use ids, never names or positions.                                                                                                        |
| Field names   | `camelCase`. Default values are left out to keep files small.                                                                                                                                                          |
| Layers        | Short names: `cu.top`, `cu.in1` … `cu.in62`, `cu.bottom`, `silk.top`, `mask.bottom`, `paste.top`, `fab.top`, `courtyard.top`, `adhesive.top`, `outline`, `mech.1`, `user.1`. Pads may use `cu.*`, `mask.*`, `paste.*`. |
| Text          | UTF-8, `\n` line endings, two-space indentation, a final newline.                                                                                                                                                      |

## Deterministic layout

The same project always produces exactly the same bytes, and small changes
produce small diffs:

- Fields appear in a fixed order (the order of the schema).
- Objects of one kind are stored as an array **sorted by id**, so creating
  objects in a different order does not change the file.
- A container that fits into 100 characters stays on one line.
- An object inside an array (one track, one wire, one symbol) is written on
  **one line**, as long as none of its values is itself long. Moving a track
  therefore changes exactly one line.

Example (`pcb/board.ewpcb`, shortened):

```json
{
  "format": "electronicwerk.pcb",
  "schemaVersion": 1,
  "id": "0a64e4a4-91f7-4c05-9e44-1c5c9b8c7d2e",
  "name": "Board",
  "stackup": {
    "layers": [
      { "type": "silkscreen", "side": "top", "color": "white" },
      { "type": "solderMask", "side": "top", "thickness": 10000, "color": "green" },
      { "type": "copper", "layer": "cu.top", "thickness": 35000 },
      {
        "type": "dielectric",
        "kind": "core",
        "thickness": 1510000,
        "material": "FR4",
        "epsilonR": 4.5,
        "lossTangent": 0.02
      },
      { "type": "copper", "layer": "cu.bottom", "thickness": 35000 },
      { "type": "solderMask", "side": "bottom", "thickness": 10000, "color": "green" },
      { "type": "silkscreen", "side": "bottom", "color": "white" }
    ],
    "finish": "HASL"
  },
  "nets": [{ "id": "1b6f…", "name": "GND", "class": "Power" }],
  "tracks": [
    {
      "id": "05c1…",
      "layer": "cu.top",
      "net": "1b6f…",
      "width": 250000,
      "start": [12700000, 5080000],
      "end": [25400000, 5080000]
    }
  ],
  "shapes": [
    {
      "id": "9e2d…",
      "layer": "outline",
      "geometry": { "rect": { "start": [0, 0], "end": [100000000, 100000000] } },
      "width": 100000
    }
  ]
}
```

## The manifest (`.ewproj`)

| Field           | Type   | Meaning                                                                                                                                             |
| --------------- | ------ | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `id`            | UUID   | Project id                                                                                                                                          |
| `name`          | string | Project name                                                                                                                                        |
| `revision`      | string | Revision (optional)                                                                                                                                 |
| `description`   | string | Description (optional)                                                                                                                              |
| `variables`     | object | User text variables, `{"AUTHOR": "Lab"}` (optional)                                                                                                 |
| `documents`     | array  | `{"id", "kind", "path"}` per document, in tree order                                                                                                |
| `rootSchematic` | UUID   | The top sheet (optional)                                                                                                                            |
| `settings`      | object | `units` (`mm`, `mil`, `inch`), `schematicGrid`, `boardGrid`, `netColors` ([net colours](../guide/nets#net-colours): net name → `#rrggbb`, optional) |
| `variants`      | array  | [Assembly variants](../guide/variants): `name`, `description`, `parts` by designator with `fitted`, `value`, `properties` (optional)                |

`kind` is one of `schematic`, `pcb`, `library`, `rules`, `outputJob`. `path`
is relative to the project folder, uses `/` and must not leave the folder.

## Schematic sheets (`.ewsch`)

| Field                                   | Content                                                                                                                                                                                                                                                                                                                                                                                                                             |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `page`                                  | `format` (`a5` … `a0`, `letter`, `legal`, `tabloid`, `custom`), `orientation`, custom `size`                                                                                                                                                                                                                                                                                                                                        |
| `titleBlock`                            | `title`, `date`, `revision`, `company`, `comments` (text variables allowed)                                                                                                                                                                                                                                                                                                                                                         |
| `symbols`                               | Placed symbols: `symbol` (library name), `unit`, `alternate` (`true`: the De Morgan body), `at`, `rotation`, `mirror`, `designator`, `value`, `footprint`, `component` (links the units of a part and its footprint), `properties`, `fields`, `flags` (`dnp`, `excludeFromBom`, `excludeFromBoard`), `instances` (designators per sheet instance, keyed by the path of sheet symbol ids: `/` for the top sheet, `/<id>/<id>` below) |
| `wires`, `buses`                        | Segments with `start` and `end`                                                                                                                                                                                                                                                                                                                                                                                                     |
| `busEntries`, `junctions`, `noConnects` | Points                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `labels`                                | Net labels: `kind` (`local`, `global`, `hierarchical`), `text`, `at`, `shape`                                                                                                                                                                                                                                                                                                                                                       |
| `powerPorts`                            | Power ports: `net`, `at`, `style` (`bar`, `ground`, …)                                                                                                                                                                                                                                                                                                                                                                              |
| `sheets`                                | Sheet symbols: `name`, `schematic` (child document id), `at`, `size`, `pins`                                                                                                                                                                                                                                                                                                                                                        |
| `texts`, `shapes`                       | Free text and graphics                                                                                                                                                                                                                                                                                                                                                                                                              |

## Boards (`.ewpcb`)

| Field             | Content                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `stackup`         | Physical layers from top to bottom (silkscreen, solder mask, copper, dielectric) and the surface finish                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `origin`          | Drill and placement origin                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `nets`            | `name` and net `class`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `footprints`      | Placed footprints with their own copy of pads, graphics, texts and 3D models (as seen from the top; `side: "bottom"` mirrors them), `component`, `designator`, `value`, `at`, `rotation`, `locked`, `attributes`                                                                                                                                                                                                                                                                                                                 |
| `tracks`          | `layer`, `net`, `width`, `start`, `end`, and `mid` for arcs                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `vias`            | `at`, `diameter`, `drill`, `net`, `from`/`to` layers (default through), `micro`, `fill` (IPC-4761: `tented`, `tentedCovered`, `plugged`, `pluggedCovered`, `filled`, `filledCovered`, `filledCapped`; missing: as the output settings say)                                                                                                                                                                                                                                                                                       |
| `zones`           | Copper pours and keep-outs: `name`, `net`, `layers`, `outline`, `holes`, `priority`, `keepout` (`tracks`, `vias`, `pads`, `pours`, `footprints`, and `maxHeight` in nm for [height areas](../guide/enclosure#keep-out-and-height-areas)), `fill` settings, `filled` (the computed copper per layer: `layer`, `points`, `holes`), `teardrop` (`true` for [teardrops](../guide/teardrops)), and `flex` (`thickness` in nm: the zone is the [flexible part](../guide/rigid-flex) of a rigid-flex board, `layers` its copper layers) |
| `texts`, `shapes` | Free text and graphics; the board outline is drawn on the `outline` layer                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `mechanical`      | [Mechanical bodies](#mechanical-bodies) of the 3D assembly (optional)                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `drcExclusions`   | Keys of [accepted DRC findings](../guide/drc#accepting-findings) (optional)                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `groups`          | [Groups](../guide/selecting-and-editing#groups): `id`, `name` (optional), `members` (ids of footprints, tracks, vias, zones, texts and shapes; each object in at most one group) (optional)                                                                                                                                                                                                                                                                                                                                      |
| `dimensions`      | [Dimensions and leaders](../guide/dimensions): `layer`, `kind` (`aligned`, `horizontal`, `vertical`, `radial`, `diameter`, `leader`), `start`, `end`, `offset`, `text` (default `"{value}"`), `units`, `precision`, `hideUnits`, `style`, `width`, `locked` (optional)                                                                                                                                                                                                                                                           |
| `rooms`           | [Rooms](../guide/rooms): `name`, `outline` (corner points), `locked` (optional)                                                                                                                                                                                                                                                                                                                                                                                                                                                  |

The zone filler stores openings of a fill as `holes`; fills imported from
KiCad cut them in with slits instead. Both read the same way.

A pad (in a footprint of a board or a library) may have a `stack`: the
[padstack](../guide/padstacks-and-via-filling), a list of
`{"layers": "inner" | "back" | {"layer": n}, "shape", "size"}` with the
copper on the inner layers, on one inner layer `n` (counted from the
footprint's own front) and on the back of the footprint where it differs
from the pad's own `shape` and `size`.

A footprint (on a board or in a library) may have `keepouts`: keep-out
areas that belong to it, each with `name`, `layers` (copper layers seen
from the footprint's own side), `outline` (in the footprint's own
coordinates) and `keepout` (the same switches as a keep-out zone); and
`netTies`: groups of pad numbers that join different nets on purpose
(`[["1", "2"]]`).

### Mechanical bodies

The `mechanical` list of a board holds the bodies of its
[enclosure](../guide/enclosure) (`type: "mechanical"` in edits):

```json
{
  "id": "…",
  "name": "Enclosure lid",
  "path": "mechanical/enclosure-lid.step",
  "kind": "lid",
  "position": [120000000, 95000000, -4000000],
  "rotation": [0, 0, 90],
  "hidden": true,
  "opacity": 40,
  "check": false
}
```

- `path` — the STEP file, relative to the project folder (the app copies
  files into `mechanical/`).
- `kind` — `enclosure` (the default, left out), `lid`, `panel`, `screw`,
  `carrier` or `other`.
- `position` — where the model's origin goes, in nm: board coordinates, z
  from the board's bottom face (`[0, 0, 0]` is left out).
- `rotation` — degrees about x, y and z, applied in that order (left out
  when 0).
- `hidden` (default `false`), `opacity` (percent, default 100) and `check`
  (default `true`) are written only when they differ from the defaults.

## Systems (`.ewsys`)

A [system](../guide/systems) in `systems/` lists its boards and how they
connect:

```json
{
  "format": "electronicwerk.system",
  "schemaVersion": 1,
  "id": "…",
  "name": "Station",
  "boards": [
    { "id": "…", "name": "Carrier", "source": { "kind": "local", "doc": "…" } },
    {
      "id": "…",
      "name": "Shield",
      "source": { "kind": "project", "path": "../Shield/Shield.ewproj", "board": "Shield" },
      "quantity": 2,
      "position": [12540000, 10000000, 10080000],
      "rotation": [0, 0, 90]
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
      "ends": [
        {
          "id": "…",
          "label": "X1",
          "connector": { "board": "…", "designator": "J2" },
          "housing": "Socket 1x04 2.54 mm"
        }
      ],
      "wires": [
        {
          "id": "…",
          "from": { "end": "…", "pin": "1" },
          "to": { "end": "…", "pin": "1" },
          "color": "red",
          "gauge": "AWG 24"
        }
      ]
    }
  ],
  "aliases": [["BUTTON", "BTN"]],
  "exclusions": ["system-missing:…"]
}
```

- `boards[].source` — `local` (a board document of this project) or
  `project` (another project, its path relative to this project or
  absolute, and the board's name or id; empty: its first board).
- `quantity` (default 1), `position` (nm, z = the board's bottom face;
  default `[0, 0, 0]`), `rotation` (degrees about x, y, z) and `hidden` are
  written only when they differ from the defaults.
- `links[].pairing` — `number` (default, left out), `mirrored` or
  `position`.
- A cable end without `connector` is a free end; a wire's `signal` and
  `length` (nm) are optional.

## Libraries, rules and output jobs

- **Library** (`.ewlib`): `symbols`, `footprints` and `components`.
  - A symbol has `prefix`, `value`, `footprint`, `datasheet`, `power`,
    `properties`, `pinText` (`hideNumbers`, `hideNames` and `nameOffset`,
    where an offset of 0 puts pin names above the pin line instead of inside
    the body) and `units`. Each unit has an optional `name`, its `pins`,
    `graphics` and `texts`, and optionally an `alternate` body (the De Morgan
    form) with its own `pins`, `graphics` and `texts`.
  - A footprint has `pads`, `graphics`, `texts`, `models` (`path`, `offset`
    in nm, `rotation` in degrees, `scale`, `hidden`), `attributes`, and
    optionally `keepouts` and `netTies` (as on a board).
  - A component (`type: "componentDef"`) has `symbol`, `footprint`, `value`,
    `manufacturer`, `mpn`, `datasheet`, `description`, `keywords`,
    `properties` and `suppliers` (`supplier`, `partNumber`, `url`). The
    `components` list and `alternate` are optional, so older libraries keep
    reading as before.
- **Rules** (`.ewrules`): `constraints` (minimum clearance, track width, via,
  drill, annular ring, hole-to-hole, copper-to-edge, silkscreen width,
  `minMicroViaDiameter`, `minMicroViaDrill`, `minMechanicalClearance` (to
  the [enclosure](../guide/enclosure); older files get 0.5 mm),
  `maxTemperatureRise` (kelvin, for the
  [current capacity](../guide/design-rules#current-capacity) of tracks;
  older files get 10), `minMaskWeb`, `maxAspectRatio` (10 means 10 : 1) and
  `minSilkTextHeight` (the [manufacturability](../guide/drc#manufacturability)
  checks; older files get 0.1 mm, 10 and 0.8 mm), and
  `allowBlindBuriedVias` and
  `allowMicroVias`, which are written only when switched on), `netClasses`
  (with `microViaDiameter` and `microViaDrill`; older files get the
  defaults 0.3 mm and 0.1 mm; `impedance`, the name of the impedance profile
  the class follows, only when it has one; `maxSkew`, the largest length
  difference of its differential pairs, only when set; `current`, the
  highest current of its nets in milliamperes, only when set) and pattern-based `assignments`
  (`GND*` → `Power`), optionally `impedanceProfiles`: the
  [impedance profiles](../guide/impedance#in-the-files) with `name`,
  `differential` (only when true), `target` (Ω), `tolerance` (%), `preset`
  (the beginner interface it was made from) and `layers` (sizes set by hand
  by copper layer: `{"cu.top": {"width", "gap"}}`), optionally
  `lengthGroups`: the [length groups](../guide/lengths) with `name`, `nets`
  (name patterns) and `tolerance`, optionally `teardrops`: the
  [teardrop](../guide/teardrops) settings when they differ from the
  defaults, and
  optionally `erc`: the settings of the
  [electrical rules check](../guide/erc#settings) that differ from the
  defaults, `severities` (check code → `error`, `warning` or `ignore`) and
  `pinMatrix` (`"output/output"` → severity, pin types in camelCase). The
  section is optional, so files without it keep schema version 1.
  Optionally `custom`: [custom rules](../guide/design-rules#custom-rules)
  with `name`, `enabled`, `condition` (query language) and `constraints`
  (`clearance`, `trackWidthMin`, `trackWidthMax`, `trackWidth`,
  `viaDiameterMin`, `viaDrillMin`, `annularRingMin`, `holeMin`,
  `holeToHoleMin`, `edgeClearance`, `creepage`, all in nm, and `current` in
  milliamperes), and `drc`: `severities` of
  the [DRC checks](../guide/drc#what-is-checked) that differ from the
  defaults. Both are optional; older files read unchanged.
- **Output job** (`.ewout`): `directory` and the ordered list of `outputs`,
  see [below](#output-jobs).

### Output jobs

```json
{
  "id": "…",
  "name": "Fabrication",
  "directory": "outputs/generated",
  "outputs": [
    { "id": "…", "name": "Gerber", "kind": "gerber" },
    { "id": "…", "name": "Bill of materials", "kind": "bom", "options": { "format": "xlsx" } },
    {
      "id": "…",
      "name": "Assembly drawing",
      "kind": "pdf",
      "options": { "content": "assembly", "paper": "a4" }
    },
    { "id": "…", "name": "3D model", "kind": "step", "enabled": false }
  ]
}
```

Every output has an `id`, a `name`, a `kind` and optionally `enabled`
(default `true`), `source` (a board id; default: the first board) and
`options`. Options that are missing take their defaults, so an empty
`options` object is left out:

| `kind`               | Options (default)                                                                                                                                                                                                        |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `gerber`             | `layers` (`[]` = fabrication layers), `protelExtensions` (`true`), `x2` (`true`), `jobFile` (`true`), `tentVias` (`true`), `silkValues` (`true`), `folder` (`"gerber"`)                                                  |
| `drill`              | `merge` (`false`), `folder` (`"gerber"`)                                                                                                                                                                                 |
| `drillMap`           | `format`: `pdf` or `svg` (`pdf`), `folder` (`"gerber"`)                                                                                                                                                                  |
| `fabricationDrawing` | `format`: `pdf` or `svg` (`pdf`), `generatedNotes` (`true`), `ipcClass`: 0 (not named) to 3 (`2`), `notes` (`[]`, one string per note), `folder` (`"gerber"`)                                                            |
| `bom`                | `columns` (`[{"field", "label"?}]`), `groupBy` (field names), `includeDnp` (`true`), `separator` (`","`), `format`: `csv`, `xlsx`, `html` (`csv`), `folder` (`"assembly"`)                                               |
| `pickAndPlace`       | `style`: `generic`, `jlcpcb`, `kicad`; `unit`: `mm`, `inch`; `boardOrigin` (`true`), `includeDnp` (`false`), `splitSides` (`false`), `mirrorBottomX` (`false`), `folder` (`"assembly"`)                                  |
| `pdf`, `svg`         | `content`: `schematic`, `board`, `assembly`; `layers` (`["cu.top", "silk.top"]`), `pagePerLayer`, `mirror`, `color`: `color`, `monochrome`; `paper`: `fit`, `a4`, `a3`, `letter`; `values`; `folder` (`"documentation"`) |
| `ipc356`             | `tentVias` (`true`), `folder` (`"netlists"`)                                                                                                                                                                             |
| `ipc2581`            | `folder` (`""`)                                                                                                                                                                                                          |
| `odb`                | `units`: `mm`, `inch` (`mm`); `compression`: `tgz`, `zip`, `none` (`tgz`; `none` writes the folder); `folder` (`""`)                                                                                                     |
| `netlist`            | `format`: `kicad`, `csv` (`kicad`), `folder` (`"netlists"`)                                                                                                                                                              |
| `archive`            | `include` (output kinds, `["gerber", "drill"]`), `file` (`"{board}-fabrication.zip"`)                                                                                                                                    |
| `step`               | `format`: `step`, `glb`, `vrml` (`step`); `origin`: `drill`, `center`, `absolute` (`drill`); `includeDnp` (`false`); `units`: `mm`, `m`, `inch` (`mm`, VRML only); `folder` (`"3d"`)                                     |
| `documentation`      | `schematic`, `board`, `assembly`, `stackup`, `bom`, `drills`, `statistics` (all `true`: the sections), `folder` (`"documentation"`)                                                                                      |
| `dxf`                | `layers` (`[]`: the outline and every mechanical and user layer with drawings), `units`: `mm`, `inch`; `separate` (`false`: one file); `folder` (`"mechanical"`)                                                         |

Layers are written as in boards (`cu.top`, `cu.in1`, `mask.bottom`,
`outline`, …). Unknown options are ignored, so newer files open in older
versions.

### Panels

An output job with a `variant` (the name of an
[assembly variant](../guide/variants)) makes its outputs for that variant.

An output job with a `panel` makes its Gerber, drill, drill map and
pick-and-place outputs for a [panel](../guide/panels) of the board. Without
`panel` (the default), they are made for a single board.

```json
{
  "id": "…",
  "name": "Fabrication",
  "directory": "outputs/generated",
  "outputs": [ … ],
  "panel": {
    "columns": 2,
    "rows": 2,
    "separation": "mouseBites",
    "gap": 2000000,
    "rails": "topBottom",
    "railWidth": 5000000,
    "fiducials": true,
    "toolingHoles": true,
    "tabs": 2,
    "tabWidth": 2000000
  }
}
```

| Field              | Default        | Meaning                                                              |
| ------------------ | -------------- | -------------------------------------------------------------------- |
| `columns`, `rows`  | `2`, `2`       | Copies side by side and above each other (1 to 50).                  |
| `separation`       | `mouseBites`   | `mouseBites` (milled gaps with tabs) or `vScore` (rectangular only). |
| `gap`              | `2000000`      | Width of the milled gaps in nm (mouse bites).                        |
| `rails`            | `topBottom`    | `none`, `topBottom`, `leftRight` or `all`.                           |
| `railWidth`        | `5000000`      | Width of a rail in nm.                                               |
| `fiducials`        | `true`         | Three fiducials on the rails.                                        |
| `toolingHoles`     | `true`         | A tooling hole in each corner of the rails.                          |
| `tabs`, `tabWidth` | `2`, `2000000` | Tabs per board edge and their width in nm (mouse bites).             |

Missing fields take their defaults. Older versions of ElectronicWerk ignore
`panel` and make the outputs for a single board.

## Versions and migrations

Each file kind has its own chain of upgrade steps. When ElectronicWerk reads a
file with an older `schemaVersion`, it upgrades the data step by step in
memory. The next save writes the current version and first copies the
original files to `.ewerk/backup/schema-v<N>/`. Files with a newer version than
the app supports are refused with a clear message instead of being
misinterpreted.

`ewerk project upgrade <project>` rewrites every file in the current version
in one go.

Version 1 is the first version of the format (ElectronicWerk 0.2).
ElectronicWerk 0.4 added the optional fields `filled` (zones) and `pinText`
(symbols) without a new version: they are left out when they are empty or
have their default value, and older versions of the app ignore them.

## Assembly progress (`assembly.json`)

The [assembly assistant](../guide/assembly) keeps its progress next to the
manifest, in `assembly.json`. It is written at once when a part is ticked
off, and is not part of the project's documents (no undo, no unsaved
changes):

```json
{
  "format": "electronicwerk.assembly",
  "schemaVersion": 1,
  "boards": {
    "7aae4ca3-5cdc-496e-8fc2-2cc678b2091c": {
      "placed": ["C1", "R1", "R3"],
      "completed": 2
    }
  }
}
```

`boards` maps a board id to the designators placed in the current build
(sorted) and the number of finished boards. The file is optional; a missing
or unreadable file means nothing is placed yet. Whether to commit it to
source control is up to you: it shares the state of a build with others.

## Design blocks

A [design block](../guide/design-blocks) is a JSON file `<name>.ewblock` in
the block folder (`blocks` beside the base library):

```json
{
  "format": "electronicwerk-block",
  "version": 1,
  "name": "USB input",
  "description": "USB-C receptacle with ESD protection",
  "origin": [25400000, 177800000],
  "schematic": [{ "type": "symbol", "id": "…", "symbol": "USB_C_Receptacle", "…": "…" }],
  "library": { "symbols": ["…"], "footprints": ["…"] },
  "board": {
    "origin": [100000000, 60000000],
    "footprints": ["…"],
    "tracks": ["…"],
    "vias": ["…"]
  }
}
```

| Field       | Content                                                                                                         |
| ----------- | --------------------------------------------------------------------------------------------------------------- |
| `origin`    | The top-left corner of the schematic part, on the grid of the sheet it came from                                |
| `schematic` | Objects as in a sheet (with their `type`): symbols, wires, buses, junctions, labels, power ports, texts, shapes |
| `library`   | The `symbols` and `footprints` the parts use, as in a library                                                   |
| `board`     | Optional: `origin` (the top-left footprint position), `footprints`, `tracks` and `vias` as in a board           |

Placing a block gives everything new ids; the ids in the file only tie its
objects together.

## Part drafts

The [part generator](../guide/part-generator) saves a draft of a part for
AI agents in `parts/<name>.part.json` (with `ewerk part extract --out` where
you like). It is not a project document: the project ignores it, and it is
safe to delete. Lengths are **millimetres**, boxes points on the page (see
[datasheets and parts](./engine-api#datasheets-and-parts)):

```json
{
  "name": "EW7021",
  "manufacturer": "Example Semiconductors",
  "mpn": "EW7021",
  "description": "Dual Low-Power Comparator",
  "datasheet": "/home/lab/datasheets/ew7021.pdf",
  "packages": [
    {
      "name": "SOIC-8",
      "family": "sop",
      "pins": 8,
      "dimensions": {
        "e": { "nom": 1.27, "source": { "page": 4, "bbox": [94, 646, 553, 661] } },
        "D": {
          "min": 4.8,
          "nom": 4.9,
          "max": 5.0,
          "source": { "page": 4, "bbox": [94, 593, 553, 608] }
        },
        "A": { "min": 1.35, "nom": 1.55, "max": 1.75 }
      },
      "source": { "page": 2, "bbox": [208, 237, 298, 252] }
    }
  ],
  "pins": [
    {
      "name": "OUT1",
      "numbers": { "SOIC-8": ["1"], "MSOP-8": ["1"], "DFN-8": ["1"] },
      "kind": "output",
      "function": "Output of comparator 1",
      "source": { "page": 2, "bbox": [81, 252, 719, 272] }
    }
  ],
  "notes": [{ "code": "pinout", "message": "Pins were read from a pinout drawing; …" }]
}
```

| Field                   | Meaning                                                                                                                                                                   |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `packages[].family`     | `sop`, `qfp`, `qfn`, `dfn`, `bga`, `sot23`, `sot223`, `sot89`, `dpak`, `dip`, `to220`, `to92`, `chip`, `header` or `other` — chooses the footprint wizard and the 3D body |
| `packages[].pins`       | Number of terminals without an exposed pad                                                                                                                                |
| `packages[].exposedPad` | An exposed pad under the body (its number is `pins + 1`; size `E2` × `D2`)                                                                                                |
| `packages[].dimensions` | JEDEC symbols (`A`, `A1`, `b`, `c`, `D`, `D1`, `D2`, `E`, `E1`, `E2`, `e`, `L` …) with `min`, `nom` and `max`; without `source` they are standard values of the package   |
| `pins[].numbers`        | Pad numbers per package name; a package without an entry does not have the pin                                                                                            |
| `pins[].kind`           | `input`, `output`, `bidirectional`, `triState`, `passive`, `powerIn`, `powerOut`, `openCollector`, `notConnected` or `unspecified`                                        |
| `source`                | Where a value was read: `page` (1-based) and optionally `bbox`                                                                                                            |

## Local state (`.ewerk/`)

| File                             | Purpose                                                                   |
| -------------------------------- | ------------------------------------------------------------------------- |
| `.ewerk/journal.jsonl`           | [Autosave journal](../guide/undo-and-recovery) (one JSON line per change) |
| `.ewerk/journal.discarded.jsonl` | The last journal you chose to discard                                     |
| `.ewerk/backup/schema-v<N>/`     | Originals of files upgraded from format version N                         |

The folder is machine-local and listed in the project's `.gitignore`.
