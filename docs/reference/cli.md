# Command-line tool (`ewerk`)

`ewerk` is ElectronicWerk's command-line interface. It contains the same engine
as the desktop app, so everything the engine can do is available in a
terminal, in scripts, in CI pipelines and to AI agents. The command set grows
with every milestone.

## Installation

Download the archive for your system from the
[latest release](https://github.com/Ujap1994/ElectronicWerk/releases/latest):

| System              | Archive                                                     |
| ------------------- | ----------------------------------------------------------- |
| Windows x64 / arm64 | `ewerk-<version>-win-x64.zip` / `…-win-arm64.zip`           |
| macOS Apple Silicon | `ewerk-<version>-mac-arm64.tar.gz`                          |
| macOS Intel         | `ewerk-<version>-mac-x64.tar.gz`                            |
| Linux x64 / arm64   | `ewerk-<version>-linux-x64.tar.gz` / `…-linux-arm64.tar.gz` |

Unpack it and move `ewerk` (`ewerk.exe` on Windows) to a folder on your `PATH`,
for example:

```sh
tar -xzf ewerk-0.2.0-linux-x64.tar.gz
sudo mv ewerk-0.2.0-linux-x64/ewerk /usr/local/bin/
ewerk --version
```

::: tip macOS
macOS quarantines downloaded programs. Run
`xattr -d com.apple.quarantine ewerk` once after unpacking.
:::

## Overview

| Command                                                 | Purpose                                               |
| ------------------------------------------------------- | ----------------------------------------------------- |
| [`ewerk project new`](#ewerk-project-new)               | Create a project from a template                      |
| [`ewerk project info`](#ewerk-project-info)             | Show a summary of a project                           |
| [`ewerk project validate`](#ewerk-project-validate)     | Check a project for errors                            |
| [`ewerk project archive`](#ewerk-project-archive)       | Write a ZIP archive of a project                      |
| [`ewerk project upgrade`](#ewerk-project-upgrade)       | Rewrite a project in the current file format          |
| [`ewerk project templates`](#ewerk-project-templates)   | List the project templates                            |
| [`ewerk project stats`](#ewerk-project-stats)           | Show the design statistics                            |
| [`ewerk schematic …`](#schematics)                      | Place parts, connect pins, run the ERC                |
| [`ewerk board …`](#boards)                              | Update, place, route and check a board                |
| [`ewerk script`](#ewerk-script)                         | Run engine calls from a file                          |
| [`ewerk mcp`](#ewerk-mcp)                               | MCP server for AI agents                              |
| [`ewerk import kicad`](#ewerk-import-kicad)             | Import a KiCad project as a new project               |
| [`ewerk import library`](#ewerk-import-library)         | Add a KiCad library to a project library              |
| [`ewerk import archive`](#ewerk-import-archive)         | Import a SnapEDA or Ultra Librarian download          |
| [`ewerk import netlist`](#ewerk-import-netlist)         | Compare a netlist with a board, or apply it           |
| [`ewerk import gerber`](#ewerk-import-gerber)           | Build a board from Gerber, drill and netlist files    |
| [`ewerk diff`](#ewerk-diff)                             | Compare two versions of a sheet or board              |
| [`ewerk outputs run`](#ewerk-outputs-run)               | Generate the manufacturing files of an output job     |
| [`ewerk outputs list`](#ewerk-outputs-list)             | List the output jobs of a project                     |
| [`ewerk outputs presets`](#ewerk-outputs-presets)       | List the presets for board makers                     |
| [`ewerk export-3d`](#ewerk-export-3d)                   | Export a board as a STEP, GLB or VRML model           |
| [`ewerk mechanical …`](#ewerk-mechanical)               | Enclosure bodies and the enclosure check              |
| [`ewerk system …`](#ewerk-system)                       | Systems of several boards and their connection check  |
| [`ewerk assembly`](#ewerk-assembly)                     | Print the assembly steps of a board with the progress |
| [`ewerk library build`](#ewerk-library-build)           | Build the base library from KiCad libraries           |
| [`ewerk library info`](#ewerk-library-info)             | Show what the base library contains                   |
| [`ewerk library search`](#ewerk-library-search)         | Search the base library                               |
| [`ewerk library categories`](#ewerk-library-categories) | The categories of the part catalog                    |
| [`ewerk library packages`](#ewerk-library-packages)     | The packages of a part                                |
| [`ewerk library duplicates`](#ewerk-library-duplicates) | Print the deduplication report                        |
| [`ewerk library pack`](#ewerk-library-pack)             | Write library packs for a library release             |
| [`ewerk library install`](#ewerk-library-install)       | Install a library pack                                |
| [`ewerk part …`](#ewerk-part)                           | Make a part from its PDF datasheet                    |
| [`ewerk rpc`](#ewerk-rpc)                               | Run an engine session over standard input and output  |
| [`ewerk call`](#ewerk-call-method-params)               | Call one engine method                                |
| [`ewerk methods`](#ewerk-methods)                       | List every engine method (with summaries)             |
| [`ewerk synth`](#ewerk-synth)                           | Generate a synthetic reference design                 |
| [`ewerk bench`](#ewerk-bench)                           | Measure opening and saving a synthetic design         |
| [`ewerk info`](#ewerk-info)                             | Show information about the engine build               |

Global options: `-h`, `--help` (also per command, for example
`ewerk project new --help`) and `-V`, `--version`.

## Projects

`<project>` is a project folder or its `.ewproj` file.

### `ewerk project new`

```text
ewerk project new <dir> [--name <name>] [--template <id>] [--width <mm>] [--height <mm>]
                        [--layers <n>] [--thickness <mm>] [--units mm|mil|inch] [--json]
```

Creates the folder `<dir>` (it must not exist or be empty) with a new project.
The name defaults to the folder name, the template to `board-2l`.

```console
$ ewerk project new "LED Blinker" --template board-2l --width 80 --height 50
Created /home/lab/LED Blinker/LED Blinker.ewproj
Project:   LED Blinker
Revision:  A
Folder:    /home/lab/LED Blinker
Documents:
  schematic  schematics/root.ewsch              0 symbols, 0 wires
  pcb        pcb/led-blinker.ewpcb              80.000 mm × 50.000 mm, 2 layers, 0 footprints, 0 tracks, 0 vias
  library    library/project.ewlib              0 symbols, 0 footprints
  rules      rules/design.ewrules               2 net classes
  outputJob  outputs/fabrication.ewout          6 outputs
```

The templates are described in [Projects](../guide/projects#step-2-template).

### `ewerk project info`

```text
ewerk project info <project> [--json]
```

Prints the summary shown above. With `--json`, the complete project snapshot
(the result of the engine method `project.open`) is printed. If the project
has unsaved work from a session that ended unexpectedly, a note says so.

### `ewerk project validate`

```text
ewerk project validate <project> [--json]
```

Checks every file and reference and lists the findings. The exit code is `1`
if there are errors, so the command fits CI pipelines:

```console
$ ewerk project validate "LED Blinker"
5 documents, 1 objects checked: 0 errors, 0 warnings.

$ ewerk project validate Broken
error   rules/design.ewrules: …: expected value at line 1 column 2 [unreadable-document]
warning schematics/stray.ewsch: `schematics/stray.ewsch` is not part of the project [unlisted-file]
3 documents, 0 objects checked: 1 errors, 1 warnings.
```

| Code (examples)             | Severity | Meaning                                                |
| --------------------------- | -------- | ------------------------------------------------------ |
| `unreadable-document`       | error    | A file is missing, unreadable or not valid             |
| `duplicate-id`              | error    | Two objects share an id                                |
| `sheet-cycle`               | error    | A sheet includes itself (directly or indirectly)       |
| `sheet-target-missing`      | error    | A sheet symbol refers to a missing schematic           |
| `unknown-net`               | error    | A track, via, zone or pad refers to a missing net      |
| `layer-not-in-stackup`      | error    | An object is on a copper layer the board does not have |
| `invalid-via`               | error    | A via's drill is not smaller than its diameter         |
| `coordinate-out-of-range`   | error    | A coordinate lies outside ±10 m                        |
| `symbol-not-in-library`     | warning  | A placed symbol is not in a project library            |
| `no-board-outline`          | warning  | The board has no outline                               |
| `builtin-variable-shadowed` | warning  | A user variable uses a built-in name                   |
| `unlisted-file`             | warning  | A native file in the folder is not part of the project |
| `unplaced-sheet`            | info     | A sheet is not placed in the hierarchy                 |

### `ewerk project archive`

```text
ewerk project archive <project> [--output <file.zip>]
```

Writes a ZIP archive with one folder containing the project file, every
document and the other files of the project folder (without `.ewerk/` and
generated outputs). The default output is `<name>.zip` next to the project
folder.

```console
$ ewerk project archive "LED Blinker"
Archived 7 files (2945 bytes) to /home/lab/LED Blinker.zip
```

### `ewerk project export-kicad`

```text
ewerk project export-kicad <project> [--output <folder>] [--json]
```

Writes the project as a KiCad project (KiCad 8 format) into a new or empty
folder; the default is `<name>-kicad` next to the project folder. Notes list
what KiCad cannot hold. See [Exporting to KiCad](../guide/export-kicad).

```console
$ ewerk project export-kicad "LED Blinker"
Wrote the KiCad project /home/lab/LED Blinker-kicad/LED_Blinker.kicad_pro (7 files)
```

### `ewerk project upgrade`

```text
ewerk project upgrade <project>
```

Rewrites every file in the current file format. Files from older versions are
backed up to `.ewerk/backup/schema-v<N>/` first.

```console
$ ewerk project upgrade "LED Blinker"
Already current; rewrote 6 files in schema version 1.
```

### `ewerk project templates`

```console
$ ewerk project templates
empty            no board
board-2l         100.000 mm × 100.000 mm, 2 layers
board-4l         100.000 mm × 100.000 mm, 4 layers
arduino-shield   68.580 mm × 53.340 mm, 2 layers
demo             no board
```

### `ewerk project stats`

```text
ewerk project stats <project> [--json]
```

Prints the [design statistics](../guide/statistics): sheets, parts, pins and
nets of the schematic, the bill of materials, and for every board its size,
area, layers, footprints, pads, holes by diameter, vias, track length,
smallest track, via and hole, and how much is routed.

```console
$ ewerk project stats "Sensor Board"
Schematic: sheets 1, parts 50, pins 297, nets 57 (named 57, with one pin 0)
BOM:       lines 6, parts to place 50, not populated 0, without footprint 0, without part number 50
Board Sensor Board: 80.0 × 60.0 mm, 48.0 cm², copper layers 2
  footprints 50 (top 45, bottom 5; SMD 48, THT 2), pads 297, vias 242
  tracks: segments 600, length 962.2 mm; thinnest 0.25 mm, smallest hole 0.3 mm
  hole 0.3 mm: 242 plated, 0 non-plated
  hole 1.0 mm: 20 plated, 0 non-plated
  routing 99.2 % (unrouted 2 of 237 connections)
```

`--json` prints the result of the engine method
[`project.statistics`](./engine-api#project-statistics).

## Schematics

The `schematic` commands edit a project's schematic with designators, pin
names and millimetres; see [Scripts and AI agents](../guide/automation). Each
command opens the project, makes its change, saves it and closes it. All of
them take `--json` for the full result.

### `ewerk schematic place`

```text
ewerk schematic place <project> <symbol> [--component] [--ref <designator>]
    [--value <text>] [--footprint <name>] [--sheet <name>] [--at <x,y>]
    [--rotate <degrees>] [--mirror] [--unit <n>]
```

Places a symbol of the project library (`R`, `LED`, …) or of the base
library (`Device:R`, copied into the project library first). With
`--component`, the name is a component of the project library (with its
value, footprint and part numbers).

| Option        | Meaning                                                                                                     |
| ------------- | ----------------------------------------------------------------------------------------------------------- |
| `--ref`       | Designator (default: the next free one, `R4`)                                                               |
| `--value`     | Value (default: the symbol's)                                                                               |
| `--footprint` | Project footprint, base library footprint, or wizard preset (`0805`, `SOIC-8`; `ewerk call design.presets`) |
| `--sheet`     | Sheet name (default: the top sheet)                                                                         |
| `--at`        | Position in millimetres, `x,y` (y up); snapped to the sheet grid. Default: a free place                     |
| `--rotate`    | Rotation in degrees, counter-clockwise                                                                      |

```console
$ ewerk schematic place "Status LED" R --value 330 --footprint 0805
Placed R1 (330) at [30.48,179.52] mm on sheet Root
```

### `ewerk schematic connect`

```text
ewerk schematic connect <project> <net> <pin>… [--style auto|label|global|power]
```

Connects pins to a net: a 2.54 mm wire from each pin and a net label at its
end (`auto`: a local label, a global label when the net spans sheets), or a
power port (`power`; nets starting with GND or VSS get the ground symbol). A
pin is `designator.pin` with the pin number or name: `R1.2`, `U1.VCC`; a name
shared by several pins (`U1.GND`) connects all of them. Pins on the net
already are skipped; a pin on another named net is an error.

```console
$ ewerk schematic connect "Status LED" LED_A R1.2 D1.A
Connected R1.2, D1.2 to LED_A
```

### `ewerk schematic set`

```text
ewerk schematic set <project> <designator> [--value <text>] [--footprint <name>]
    [--rename <designator>] [--property KEY=VALUE]…
```

Changes a part on every sheet (all its units). `--property MPN=…` sets a
property; an empty value (`--property MPN=`) removes it.

### `ewerk schematic list` / `nets`

`list` prints every part with its value, footprint and the net of each pin;
`nets` prints every net with its pins. Local nets carry the sheet path
(`/LED_A`); power and global nets do not.

```console
$ ewerk schematic list "Status LED"
C1       100n         Chip_0603_1608Metric         1=VCC 2=GND
D1       green        Chip_0805_2013Metric         1=GND 2=/LED_A
R1       330          Chip_0805_2013Metric         1=VCC 2=/LED_A
```

### `ewerk schematic no-connect`

```text
ewerk schematic no-connect <project> <pin>…
```

Puts no-connect flags on pins that stay open on purpose (the ERC then accepts
them).

### `ewerk schematic annotate`

Numbers the parts whose designator ends in `?`; `--all` numbers every part
again.

### `ewerk schematic erc`

Runs the [electrical rules check](../guide/erc). Exit code `1` if there are
errors.

```console
$ ewerk schematic erc "Status LED"
ERC: 0 errors, 0 warnings
```

### `ewerk schematic netlist`

```text
ewerk schematic netlist <project> [--format kicad|csv] [-o <file>]
```

Writes the netlist to standard output or a file.

## Boards

The `board` commands work on the first board of a project (`--board <name>`
for another one). Positions are millimetres, rotations degrees.

### `ewerk board update`

Brings the board up to date with the schematic, like
[Update board from schematic](../guide/schematic-to-board): new footprints
(below the board outline), nets, values and footprint changes.

### `ewerk board place`

```text
ewerk board place <project> <designator> --at <x,y> [--rotate <degrees>] [--side top|bottom]
```

Puts a footprint at an exact position, rotation and side.

### `ewerk board arrange`

```text
ewerk board arrange <project> [<designator>…] [--gap <mm>]
```

Puts footprints in rows inside the board outline, in designator order:
the given ones, or all that are not on the board yet.

### `ewerk board route`

```text
ewerk board route <project> [--net <name>]… [--layer <cu.layer>]… [--width <mm>]
                  [--no-vias] [--ripup]
```

Routes the unrouted connections with the
[built-in autorouter](../guide/autorouter): 45° bends, on the copper layers
of `--layer` (`cu.top`, `cu.in1`, …, `cu.bottom`; default every layer) with
through vias between them (`--no-vias`: every connection stays on one
layer), rip-up and reroute, the sizes of the design rules (or `--width` for
every net). `--ripup` takes the unlocked tracks and vias of the nets out
first and routes them from scratch. `--net LED_A` also finds the local net
`/LED_A`. Connections without a way are listed; the routing (with the zones
filled again) is one undo step.

```console
$ ewerk board route "Status LED"
Routed 3 connections; 0 still unrouted
```

### `ewerk board info`

The board outline, copper layers, every footprint with position, rotation and
side, and the number of tracks, vias and unrouted connections.

### `ewerk board fill-zones` / `drc`

`fill-zones` fills the copper zones. `drc` runs the
[design rules check](../guide/drc); exit code `1` if there are errors.

```console
$ ewerk board drc "Status LED"
warning silk-width       Silkscreen line width 0.12 mm is less than 0.15 mm (board constraints)
…
DRC: 0 errors, 3 warnings, 0 unrouted
```

### `ewerk board designators`

Places the hidden designators of the board on the silkscreen beside their
parts (or inside large ones), clear of pad openings, holes, silkscreen lines
and texts and the board edge, and shows them
([placing designators](../guide/layout-editor#placing-designators)).
`--dry-run` only counts, `--json` prints the result of
[`pcb.placeDesignators`](./engine-api#pcb-placedesignators).

```console
$ ewerk board designators "Status LED"
Placed 12 designators; no room for 1: R7
```

### `ewerk board widen`

Makes every track narrower than the width of its net class (or custom rule)
as wide as the clearances, the board edge, non-plated holes and keep-out
areas allow, up to that width, and fills the zones again
([widening tracks](../guide/routing#widening-tracks)). `--net PATTERN`
(repeatable, `*` and `?`) limits it to some nets, `--dry-run` only lists
what would change, `--json` prints the result of
[`pcb.widenTracks`](./engine-api#pcb-widentracks).

```console
$ ewerk board widen "Status LED" --net "+*V*"
Widened 12 tracks (0.18 m), filled 2 zones again
```

### `ewerk board export-dsn` / `import-ses`

```text
ewerk board export-dsn <project> [--output <file.dsn>] [--board <name>]
ewerk board import-ses <project> <file.ses> [--board <name>]
```

Hands the board to an external autorouter: `export-dsn` writes a Specctra
DSN file (default `<board>.dsn` next to the project), `import-ses` reads the
router's session file and replaces the unlocked routing of the routed nets,
then saves. See [External autorouters](../guide/autorouter).

```console
$ ewerk board import-ses "LED Blinker" "LED Blinker.ses"
Imported 14 tracks and 2 vias (replaced 3 tracks and 0 vias)
```

## Import

The import commands read KiCad and Eagle files and netlists; they never
change them.
See [Importing KiCad projects](../guide/import-kicad) and
[Netlists](../guide/netlists) for what is imported and how.

### `ewerk import kicad`

```text
ewerk import kicad <source> <dir> [--name <name>] [--json]
```

Imports the KiCad project `<source>` (the `.kicad_pro` file, its schematic or
board, or a folder with exactly one KiCad project) into the new project
folder `<dir>` (it must not exist or be empty). The name defaults to the name
of the KiCad project. The command prints the counts and every finding of the
import report, and writes the report into the project as
`kicad-import-report.md`:

```console
$ ewerk import kicad blinky/blinky.kicad_pro Blinky
Imported blinky/blinky.kicad_pro into /home/lab/Blinky
3 board graphics, 8 footprints, 10 labels, 1 library footprints, 2 library symbols, 7 nets, 22 pads, 3 sheet texts and graphics, 2 sheets, 17 symbols, 14 tracks, 2 vias, 19 wires, 1 zones
info    blinky.kicad_dru: 1 custom design rules are imported into the design rules [custom-rules]
info    sym-lib-table: the symbol library `Device` is outside the project; the symbols the design uses were imported from the design itself [external-library]
info    blinky.kicad_pcb: `dimension` items are not imported [unsupported-item]
Report: /home/lab/Blinky/kicad-import-report.md
```

With `--json`, the result of the engine method
[`import.kicad`](./engine-api#import-kicad) is printed: the project snapshot,
the report and the report file. The exit code is `1` if the report contains
errors (the project is created anyway).

### `ewerk import eagle`

```text
ewerk import eagle <source> <dir> [--name <name>] [--json]
```

Imports an Eagle project (XML, Eagle 6 to 9): `<source>` is the schematic
(`.sch`) or the board (`.brd`); the other file of the same name next to it
is read too. Works like [`ewerk import kicad`](#ewerk-import-kicad); the
report is written as `eagle-import-report.md`. See
[Importing Eagle projects](../guide/import-eagle).

### `ewerk import gerber`

```text
ewerk import gerber <dir> <files…> [--name <name>] [--role FILE=ROLE]… [--dry-run] [--json]
```

Builds an editable board from Gerber, Excellon drill and IPC-D-356 files in
a new project folder `<dir>`. `<files…>` are files, folders with them or
ZIP archives. Each file gets the role ElectronicWerk reads from it (X2 file
function, file name or content); `--role` sets another one, for example
`--role board.gko=outline` or `--role notes.txt=ignore`. Roles: `cu.top`,
`cu.in1` …, `cu.bottom`, `mask.top`, `mask.bottom`, `paste.top`,
`paste.bottom`, `silk.top`, `silk.bottom`, `outline`, `drill`, `netlist`,
`ignore`. `--dry-run` only lists the files with their roles. The name is
taken from the first file or folder unless `--name` is given.

```text
$ ewerk import gerber ~/Projects/Blinky blinky-gerbers.zip
Built blinky-gerbers from 13 files into /home/lab/Projects/Blinky
4 copper layers, 14 tracks, 2 vias, 22 pads (8 parts), 1 zones, 7 nets (7 named in the files)
Report: /home/lab/Projects/Blinky/gerber-import-report.md
```

See [Gerber files to a board](../guide/gerber-import).

### `ewerk import library`

```text
ewerk import library <source> --project <project> [--nickname <name>] [--json]
```

Adds the symbols and footprints of a KiCad or Eagle library to the first
library of the project and saves it. `<source>` is a symbol library
(`.kicad_sym`), a KiCad 10 symbol library folder (`.kicad_symdir`), a
footprint library folder (`.pretty`), a single footprint (`.kicad_mod`) or an
Eagle library (`.lbr`). The names get the prefix `<nickname>:`, which defaults
to the library's file name without extension. Names that the library has
already are skipped:

```console
$ ewerk import library ~/kicad/MyParts.pretty --project Blinky
Added 0 symbols and 12 footprints to the project library.
```

### `ewerk import archive`

```text
ewerk import archive <source> --project <project> [--nickname <name>] [--use-library] [--dry-run] [--json]
```

Imports a part downloaded from an [online part library](../guide/online-parts)
(SnapEDA, Ultra Librarian, or any KiCad ZIP; also a single `.kicad_sym`,
`.kicad_mod` or STEP file) into the first library of the project, copies its
3D models into `3d/<nickname>/` and saves the project. The names get the
prefix `<nickname>:` (default: the provider, else the file name).
`--use-library` takes the base library's footprint instead of a downloaded
one that the base library has already (identical, the same pads or pads
within 0.05 mm); `--dry-run` only lists the content:

```console
$ ewerk import archive ~/Downloads/ul_OPAMP-DEMO.zip --project Amp
ul_OPAMP-DEMO.zip (UltraLibrarian)
  symbol    UltraLibrarian:OPAMP-DEMO
  footprint UltraLibrarian:DBV0005A
  3D model  DBV0005A.step
Added 1 symbols, 1 footprints and 1 3D models (0 replaced by the base library, 0 already there).
```

With `--json` the result of [`import.archive`](./engine-api#import-archive)
is printed (with `--dry-run`, that of `import.archivePreview`).

### `ewerk import netlist`

```text
ewerk import netlist <source> --project <project> [--apply] [--json]
```

Compares the netlist `<source>` (KiCad `.net`, KiCad XML or CSV) with the
first board of the project. The exit code is `0` if the board connects
exactly like the netlist and `1` if it does not, so the command fits CI
pipelines. With `--apply`, the pads get the nets of the netlist, the project
is saved and the exit code is `0`:

```console
$ ewerk import netlist blinky/blinky.net --project Blinky
kicad netlist: 7 nets, 8 components. 7 of 7 connected nets match the board (7 with the same name).

$ ewerk import netlist changed.csv --project Blinky
csv netlist: 8 nets, 8 components. 6 of 6 connected nets match the board (6 with the same name).
  D1-2: netlist /LED_B (not connected) / board /LED_A
  R3-2: netlist /LED_A (not connected) / board /LED_A
Run with --apply to change 1 pads.
```

With `--json`, the result of the engine method
[`import.netlist`](./engine-api#import-netlist) is printed.

## Comparing versions

### `ewerk diff`

```text
ewerk diff <older> <newer> [--json]
```

Compares two versions of a document file (`.ewsch`, `.ewpcb`, `.ewlib`,
`.ewrules`, `.ewout`, `.ewsys`) object by object and prints one line per
difference: `+` added, `-` removed, `~` changed (with the changed fields),
then the counts. The exit code is 1 if the files differ, 0 if not. A file
without an extension — a Git revision given as `<(git show REV:path)` —
takes the kind of the other file. `--json` prints the result of
[`compare.files`](./engine-api#compare-files).

```console
$ ewerk diff <(git show HEAD~1:pcb/sensor-board.ewpcb) pcb/sensor-board.ewpcb
~ footprint C3 (at)
+ track N00041
14 added, 0 removed, 1 changed
```

See [Comparing versions](../guide/compare).

## Outputs

The output jobs of a project generate the manufacturing files: Gerber, drill,
drill map, bill of materials, placement, PDF and SVG prints, IPC-D-356,
IPC-2581, ODB++, netlists and ZIP packages (see
[Output jobs](../guide/outputs)).

### `ewerk outputs run`

```sh
ewerk outputs run <project> [--job <name or id>] [--output <name or id>]… [--json]
```

Runs an output job and writes its files into the job's output folder inside
the project (`outputs/generated` by default). Without `--job` the first job of
the project runs. `--output` (repeatable) runs only these outputs; the others
are reported as skipped.

```text
$ ewerk outputs run ~/Projects/Blinky
Fabrication → /Users/me/Projects/Blinky/outputs/generated
  done     Gerber                   10 files
  done     Drill                    2 files
  done     Drill map                1 file
  done     Bill of materials        1 file
  done     Pick and place           1 file
  done     IPC-D-356 netlist        1 file
  done     Schematic PDF            1 file
  done     Assembly drawing         1 file
  done     Fabrication package      1 file
```

The exit code is 1 when an output fails (for example a board output in a
project without a board). `--json` prints the report of
[`outputs.run`](./engine-api#outputs-run).

### `ewerk outputs list`

```sh
ewerk outputs list <project> [--json]
```

Lists the output jobs with their folder and outputs (`+` switched on, `-`
switched off).

### `ewerk outputs presets`

```sh
ewerk outputs presets [--json]
```

Lists the [presets for board makers](../guide/ordering#presets) with what they
contain.

## Assembly

### `ewerk assembly`

```text
ewerk assembly <project> [--order size|value|count|designator]
                         [--first-side top|bottom] [--board <name>] [--json]
```

Prints the steps of the [assembly assistant](../guide/assembly) for a board
(the first board by default) as a checklist, with the progress saved in the
project's `assembly.json`. Each line is one group of equal parts: its side,
value, footprint and designators, `[x]` for placed parts.

| Option         | Default | Meaning                                                                                |
| -------------- | ------- | -------------------------------------------------------------------------------------- |
| `--order`      | `size`  | `size` (small parts first), `value`, `count` (largest groups first) or `designator`.   |
| `--first-side` | `top`   | The side to start with. SMD parts of both sides always come before through-hole parts. |
| `--board`      |         | The board by name.                                                                     |
| `--json`       |         | The result of the engine method [`assembly.plan`](./engine-api#assembly).              |

```console
$ ewerk assembly "Sensor Board"
Sensor Board: 0 of 50 parts placed
  1. top    10k          R_0603                       [ ] R1  [ ] R3  [ ] R4  …
  2. top    100n         C_0603                       [ ] C1  [ ] C2  [ ] C4  …
  3. top    NPN          SOT-23                       [ ] Q1  [ ] Q2  [ ] Q3
  4. top    IC_8         SOIC-8                       [ ] U1  [ ] U2  [ ] U3  …
  5. top    MCU_64       QFP-64                       [ ] U4  [ ] U5
  6. bottom 10k          R_0603                       [ ] R2  [ ] R11  [ ] R12  [ ] R19
  7. bottom 100n         C_0603                       [ ] C3
  8. top    Header       PinHeader_1x10_P2.54mm       [ ] J1  [ ] J2
```

To tick parts off from a script, call
[`assembly.mark`](./engine-api#assembly) with [`ewerk script`](#ewerk-script):

```sh
echo '{"method": "assembly.mark", "params": {"designators": ["R1", "R3"], "placed": true}}' \
  | ewerk script - --project "Sensor Board"
```

The progress is saved at once; the project's documents are not changed.

## 3D export

### `ewerk export-3d`

```sh
ewerk export-3d <project> [-o <file>] [--format step|glb|vrml] [--board <name or id>]
                [--origin drill|center|absolute] [--include-dnp] [--units mm|m|inch]
                [--mechanical] [--json]
```

Exports a board with its parts as a 3D model (see
[3D models: STEP, GLB and VRML](../guide/export-3d)). Without `--board` the
first board of the project is exported; without `-o` the file is written to
the current folder as `<board>.step` (`.glb`, `.wrl`). `--origin` chooses the
origin (the drill and placement origin by default), `--include-dnp` also
exports parts marked “do not populate”, `--units` sets the units of VRML
files. `--mechanical` also writes the shown
[mechanical bodies](../guide/enclosure#export-the-assembly) — the
enclosure — into the file.

```text
$ ewerk export-3d ~/Projects/Blinky -o ~/Mechanics/blinky.step
Blinky → /Users/me/Mechanics/blinky.step (390553 bytes)
  8 parts placed, 5 exact models, 0 from meshes
```

The 3D models are looked up like in the [3D view](../guide/view-3d#parts-and-their-3d-models).
Models that were not found are listed (`not found: …`); the board and the
other parts are still written. GLB and VRML need meshes: models of the base
library have them, STEP models get one when the board is first shown in the
app's 3D view (the command line cannot convert STEP files). `--json` prints
the report of [`board3d.export`](./engine-api#board3d-export).

## Enclosure

### `ewerk mechanical`

```text
ewerk mechanical list <project> [--board <name>] [--json]
ewerk mechanical add <project> <file.step> [--board <name>] [--name <name>]
                     [--kind enclosure|lid|panel|screw|carrier|other]
                     [--at <x,y,z>] [--rotate <x,y,z>] [--json]
ewerk mechanical move <project> <body> [--board <name>] [--at <x,y,z>] [--rotate <x,y,z>]
ewerk mechanical remove <project> <body> [--board <name>]
ewerk mechanical check <project> [--board <name>] [--clearance <mm>]
                       [--default-height <mm>] [--json]
ewerk mechanical enclosure <project> [--board <name>] [--margin <mm>] [--json]
ewerk mechanical section <project> [--board <name>] [--z <mm>] [--json]
ewerk mechanical outline <project> [--board <name>] [--clearance <mm>] [--dry-run] [--json]
ewerk mechanical areas <project> [--board <name>] [--step <mm>] [--json]
```

The [enclosure and mechanical check](../guide/enclosure) on the command
line. Bodies are named by name or id; positions are millimetres in board
coordinates with z from the board's bottom face, rotations degrees about x,
y and z. Every command that changes the board saves the project.

- `add` copies a STEP file into the project's `mechanical/` folder and
  places it (default: the board's centre, z = 0).
- `move` places or turns a body; `remove` takes it off the board (the file
  stays).
- `check` runs the enclosure check and prints the findings with the place
  in 3D. **It exits with 1 if there are errors** (collisions), so it can
  guard a build like [`ewerk board drc`](./cli#ewerk-board-fill-zones-drc).
- `enclosure` makes a [simple box](../guide/enclosure#make-a-simple-box)
  that fits the board and adds it.
- `section` prints the cross-section of the bodies at a height (the
  polygons with `--json`).
- `outline` sets the board outline from the room inside the enclosure
  (`--dry-run` only prints it); `areas` adds the keep-out and height areas.

```console
$ ewerk mechanical enclosure Blinky
Added a box enclosure, inside 41 × 31 × 17 mm, with 0 bosses: mechanical/enclosure-bottom.step and mechanical/enclosure-lid.step
$ ewerk mechanical list Blinky
Enclosure bottom         enclosure  at 120, 95, -4 mm, turned 0, 0, 0°  mechanical/enclosure-bottom.step
Enclosure lid            lid        at 120, 95, -4 mm, turned 0, 0, 0°  mechanical/enclosure-lid.step
Minimum clearance: 0.5 mm
$ ewerk mechanical move Blinky "Enclosure lid" --at 120,95,-9
Moved Enclosure lid.
$ ewerk mechanical check Blinky
error   J1 collides with Enclosure lid [mechanical-collision] at 103.68, 83.68, 8.00 mm
Note: 4 STEP files have curved faces and no mesh yet (see --json); open the board's 3D view in the app once.
Note: 7 parts without a 3D model were checked as boxes.
Enclosure check: 1 errors, 0 warnings (71 ms)
$ echo $?
1
$ ewerk mechanical outline Blinky --dry-run
Would set the board outline with 4 corners from the enclosure:
  100.000, 110.000 mm
  100.000, 80.000 mm
  140.000, 80.000 mm
  140.000, 110.000 mm
$ ewerk mechanical areas Blinky
Added 0 keep-out areas and height areas:
  top: parts up to 10.5 mm
  bottom: parts up to 3 mm
$ ewerk export-3d Blinky --mechanical -o assembly.step
Blinky → assembly.step (421176 bytes)
  10 parts placed, 7 exact models, 0 from meshes
```

The command line reads STEP files whose faces are all flat itself (like the
boxes ElectronicWerk makes). Models with curved faces need the meshes the
app makes when it shows the board in 3D; until then bodies of that kind are
left out of the check and parts are checked as boxes, and the check says
so. `--json` prints the reply of
[`mechanical.check`](./engine-api#mechanical-check) with the files.

## Systems

### `ewerk system`

```text
ewerk system new <project> <name>
ewerk system list <project> [--json]
ewerk system add-board <project> [--system <name>] (--board <name> | --other <project> [--other-board <name>])
                       [--name <name>] [--quantity <n>]
ewerk system link <project> <board:designator> <board:designator> [--system <name>]
                  [--pairing number|mirrored|position]
ewerk system stack <project> <board> [--system <name>] [--gap <mm>] [--flip]
ewerk system check <project> [--system <name>] [--json]
ewerk system outputs <project> [--system <name>] [--dir <folder>] [--json]
ewerk system export-3d <project> [--system <name>] [-o <file.step>]
```

[Systems of several boards](../guide/systems) on the command line. Without
`--system` the first system of the project is used. Boards are named by
their name in the system.

- `new` creates a system; `add-board` adds a board of this project
  (`--board`) or of another project (`--other`, stored relative to this
  project); `link` joins two connectors that mate.
- `stack` places a board on the connector it mates with (the board must be
  the second one of a connection); `--gap` sets the distance, `--flip`
  turns the board over.
- `check` runs the connection check across the boards and the collision
  check in 3D. **It exits with 1 if there are errors.**
- `outputs` writes the bill of materials, the connection report, the wiring
  lists, the harness drawings (PDF and SVG) and the 3D assembly;
  `export-3d` only the STEP file.

```console
$ ewerk synth system Station
$ ewerk system list Station
Station
  board  Carrier          this project: Carrier
  board  Shield           this project: Shield
  board  Front panel      this project: Front panel
  link   Carrier:J1 ↔ Shield:P1
  cable  W1 (4 wires)
$ ewerk system check Station
error   Carrier J2 pin 4 carries BUTTON but Front panel J1 pin 4 carries BTN (cable W1) [system-mismatch]
error   SDA and SCL are swapped: Carrier J1 pins 5 and 6 meet Shield P1 pins 6 and 5 [system-mismatch]
warning Carrier J1 pin 11 carries A0 but Shield P1 pin 12 is not connected [system-missing]
System Station: 2 errors, 1 warnings
$ ewerk system stack Station Shield
Placed Shield at 12.54, 10, 10.08 mm, turned 0° (8.5 mm above the connector's board).
```

## Library

The library commands work on the [base library](../guide/library). Every
command takes these options:

| Option        | Meaning                                                                                                                                                   |
| ------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `--dir <dir>` | The library folder. Default: `EW_LIBRARY_DIR`, or the app's library folder (`<config>/ElectronicWerk/library`), so the CLI and the app share one library. |
| `--json`      | Print machine-readable JSON (the result of the engine method).                                                                                            |

### `ewerk library build`

```text
ewerk library build [--kicad <dir>] [--symbols <dir>] [--footprints <dir>] [--models <dir>]
                    [--meshes <dir>] [--version <text>] [--license-file <file>] [--dir <dir>] [--json]
```

Builds the library from KiCad libraries and replaces the current index (your
[duplicate decisions](../guide/duplicates) are kept and applied again).
`--kicad` takes a KiCad installation or a folder with the library
repositories and finds the symbol, footprint and 3D model folders in it;
`--symbols`, `--footprints` and `--models` name them one by one. `--meshes`
adds tessellated 3D models (`<Library>.3dshapes/<name>.glb`, made by the
[tessellator](../development/library#tessellating-the-3d-models)).

```console
$ ewerk library build --kicad kicad --meshes meshes --version demo
Built in 0.0 s
Library:  /home/lab/.config/ElectronicWerk/library
Source:   KiCad demo (CC-BY-SA-4.0 WITH KiCad-libraries-exception)
symbols:  6 (5 shown, the others merged into duplicates)
footprints:6 (5 shown, the others merged into duplicates)
models:   4 (3 shown, the others merged into duplicates)
Groups:   3 exact, 3 near (3 to review), 1 alias
Meshes:   4
```

Problems while reading the libraries are listed below the summary, grouped
by code (for example custom pads that are simplified).

### `ewerk library info`

```text
ewerk library info [--dir <dir>] [--json]
```

Prints the same summary as `build`. The exit code is `1` if there is no
library.

### `ewerk library search`

```text
ewerk library search <text> [--kind symbol|footprint|model] [--library <name>]
                     [--category <path>] [--limit <n>] [--dir <dir>] [--json]
```

Searches like the [library manager](../guide/library#searching): every word
must match the start of a word, words with punctuation are phrases, an entry
named exactly like the search comes first. `--category` keeps the parts of a
[catalog category](../guide/library#categories) (`passive/resistor`,
`ic/mcu/ST`; `*` for every part).

```console
$ ewerk library search 0805 --kind footprint
footprint Demo:C_0805  Capacitor SMD 0805 (demo)
footprint Demo:R_0805  Resistor SMD 0805 (demo)
footprint Demo:R_0805_Wide  Resistor SMD 0805, wider pad spacing (demo)
3 matches in 0.2 ms
```

### `ewerk library categories`

```text
ewerk library categories [--dir <dir>] [--json]
```

The categories of the [part catalog](../guide/library#the-part-catalog) with
their number of parts, indented by level:

```console
$ ewerk library categories
    525  passive
    105    passive/resistor
     23    passive/capacitor
  16761  ic
   5362    ic/mcu
   2856      ic/mcu/ST
…
```

### `ewerk library packages`

```text
ewerk library packages <library:name> [--dir <dir>] [--json]
```

The packages of a part: its own footprint (`(the symbol names its
footprint)`), or the footprints that fit a basic part, the common ones first
(marked `*`):

```console
$ ewerk library packages Device:LED
* LED_SMD:LED_0603_1608Metric  2 pads, smd, 3D
* LED_SMD:LED_0805_2012Metric  2 pads, smd, 3D
* LED_SMD:LED_1206_3216Metric  2 pads, smd, 3D
* LED_THT:LED_D3.0mm  2 pads, tht, 3D
* LED_THT:LED_D5.0mm  2 pads, tht, 3D
  LED_SMD:LED_1206_3216Metric_ReverseMount_Hole1.8x2.4mm  2 pads, smd, 3D
…
```

### `ewerk library duplicates`

```text
ewerk library duplicates [--markdown] [--dir <dir>]
```

Prints the [deduplication report](../guide/duplicates#the-deduplication-report)
with the current decisions, as JSON or (with `--markdown`) as Markdown:

```console
$ ewerk library duplicates --markdown
# Library deduplication report

Tolerance for near duplicates: 0.050 mm

| Kind | Entries | Exact groups | Near groups | Alias groups | Merged | Pending review |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| symbol | 6 | 1 | 1 | 1 | 1 | 1 |
| footprint | 6 | 1 | 1 | 0 | 1 | 1 |
| model | 4 | 1 | 1 | 0 | 1 | 1 |

## Exact duplicates

- **Demo:R** (symbol, merge): same name and drawing
  - Demo_Copy:R
…
```

### `ewerk library pack`

```text
ewerk library pack <out> [--prefix <text>] [--name <text>] [--version <text>] [--dir <dir>] [--json]
```

Writes the [library packs](../development/library#packs) of the library to
`<out>`: the index pack, one mesh pack per 3D library and `manifest.json`
with the size and SHA-256 checksum of every pack. File names start with
`--prefix` (default `ewerk-library`).

```console
$ ewerk library pack packs --prefix ewerk-library-demo --name "Demo library" --version demo
Wrote 2 packs (0.0 MB) and manifest.json to packs
```

### `ewerk library install`

```text
ewerk library install <pack> [--dir <dir>] [--json]
```

Installs a pack: an index pack replaces the index (after checking that it
opens), a mesh pack adds its meshes to the mesh cache (each checked against
its name, which is its content hash). A damaged pack is refused and the
library stays as it was.

```console
$ ewerk library install packs/ewerk-library-demo-meshes-Demo.zip
Installed: index unchanged, 3 meshes
```

## Parts from datasheets

### `ewerk part`

```text
ewerk part text <datasheet.pdf> [--from <page>] [--to <page>]
ewerk part extract <datasheet.pdf> [--out <draft.json>] [--json]
ewerk part generate <draft.json> --project <dir> --package <name>
                    [--library <name>] [--density least|nominal|most]
                    [--name <part name>] [--no-model] [--json]
```

The [part generator](../guide/part-generator) on the command line:

- `text` prints the text of datasheet pages line by line (tables keep their
  rows) — handy to check a draft or to give to a script.
- `extract` recognises the part: its name, manufacturer, packages with their
  dimensions and pins with their pad numbers per package. It prints a
  summary (or the draft with `--json`) and writes the draft to `--out`. The
  draft is JSON (see [part drafts](./file-format#part-drafts)); correct it
  with any editor or an AI agent.
- `generate` makes the symbol, the footprint (IPC-7351 lands at the given
  density), the 3D model (`models/<footprint>.step`, unless `--no-model`) and
  the component of one package in a library of the project (the first one,
  or `--library`) and saves the project. It notes parts that are already in
  a library with nearly the same package.

```console
$ ewerk synth datasheets sheets
Wrote synthetic datasheet: sheets/ew7021.pdf
Wrote synthetic datasheet: sheets/ew4410.pdf
$ ewerk part extract sheets/ew7021.pdf --out ew7021.part.json
EW7021 (Example Semiconductors)
Package DFN-8: 9 pins, 9 of 9 dimensions from the datasheet
Package MSOP-8: 8 pins, 0 of 9 dimensions from the datasheet
Package SOIC-8: 8 pins, 9 of 9 dimensions from the datasheet
Draft written to ew7021.part.json
$ ewerk part generate ew7021.part.json --project board --package SOIC-8
Generated EW7021_SOIC-8: symbol EW7021_SOIC-8, footprint SOIC-8_3.9x4.9mm_P1.27mm, 3D model models/SOIC-8_3.9x4.9mm_P1.27mm.step
$ ewerk part text sheets/ew7021.pdf --from 2 --to 2
--- page 2
EW7021 Pin Configuration and Functions
3 Pin Configuration and Functions
Table 3-1. Pin Functions
PIN TYPE DESCRIPTION
NAME SOIC-8, MSOP-8 DFN-8
OUT1 1 1 O Output of comparator 1
…
```

## Engine access

### `ewerk rpc`

```text
ewerk rpc [--events] [--no-journal]
```

Runs a **session** with one open project: read one JSON request per line from
standard input, write one JSON reply per line to standard output. This is how
scripts and AI agents edit projects step by step, with undo and the autosave
journal, exactly like the desktop app.

- **JSON-RPC 2.0**: requests with `"jsonrpc": "2.0"` get JSON-RPC 2.0 replies.
  Errors have numeric codes (`-32700` parse error, `-32600` invalid request,
  `-32601` method not found, `-32602` invalid params, `-32603` internal,
  `-32000` every other engine error) and the engine's code in
  `error.data.code` (for example `noProject`). Notifications (no `id`) get no
  reply; a batch (a JSON array) gets an array of replies.
- **Short form**: `{"id": …, "method": "…", "params": …}`; the reply carries
  the same `id` plus `result` or `error` with the engine's error code (see the
  [Engine API](./engine-api)).
- `--events` also writes the engine's events as `{"event": …}` lines.
- `--no-journal` disables the autosave journal (useful for throw-away edits).

```console
$ ewerk rpc --events
{"id":1,"method":"project.open","params":{"path":"LED Blinker"}}
{"id":1,"result":{"name":"LED Blinker","revision":"A", …}}
{"event":{"type":"project","action":"opened","path":"/home/lab/LED Blinker/LED Blinker.ewproj"}}
{"id":2,"method":"project.setProperties","params":{"revision":"B"}}
{"id":2,"result":{"dirty":true,"canUndo":true,"undoLabel":"set-project-properties", …}}
{"event":{"type":"changed","changeSet":{"cause":"commit", …}}}
{"id":3,"method":"project.save"}
{"id":3,"result":{"written":["LED Blinker.ewproj"],"deleted":[], …}}
```

Example in Python:

```python
import json, subprocess

engine = subprocess.Popen(["ewerk", "rpc"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True)

def call(method, params=None, _id=[0]):
    _id[0] += 1
    engine.stdin.write(json.dumps({"id": _id[0], "method": method, "params": params}) + "\n")
    engine.stdin.flush()
    reply = json.loads(engine.stdout.readline())
    if "error" in reply:
        raise RuntimeError(reply["error"]["message"])
    return reply["result"]

project = call("project.create", {"path": "Sensor", "name": "Sensor", "template": "board-4l"})
call("project.setProperties", {"variables": {"AUTHOR": "Hardware Lab"}})
call("project.save")
```

### `ewerk call <method> [params]`

Calls one engine method on a fresh engine and prints the JSON reply. `params`
is a JSON value and defaults to `null`. Because every call starts a new
engine, use [`ewerk rpc`](#ewerk-rpc) for anything that needs an open project.

```console
$ ewerk call engine.ping '{"hello": "world"}'
{"result":{"echo":{"hello":"world"},"pong":true}}

$ ewerk call project.probe '{"path": "LED Blinker"}'
{"result":{"exists":true,"hasRecovery":false,"manifestPath":"…/LED Blinker.ewproj","name":"LED Blinker","path":"…","valid":true}}
```

::: tip Quoting on Windows
In PowerShell, wrap JSON in single quotes and escape inner double quotes:
`ewerk call engine.ping '{\"hello\": \"world\"}'`.
:::

### `ewerk methods`

Lists every engine method, one per line (see the [Engine API](./engine-api)).
With `--json`, every method with a one-line summary:

```console
$ ewerk methods --json | jq '.methods[] | select(.name == "design.route")'
{
  "name": "design.route",
  "summary": "{\"nets\"?, \"layers\"?: [\"top\", \"bottom\"], \"width\"? (mm), \"board\"?}. Routes the unrouted connections one by one …"
}
```

### `ewerk script`

```text
ewerk script <file> [--project <folder>] [--keep-going] [--dry-run] [--json]
```

Runs engine calls from a file in one session. The file is JSON Lines (one
`{"method", "params"}` per line; empty lines and lines starting with `#` or
`//` are skipped), a JSON list of steps, or `{"project", "steps"}` (the
project relative to the script). `-` reads standard input.

- `--project` opens a project first and saves it at the end (if something
  changed).
- The first failing step stops the script and the exit code is `1`;
  `--keep-going` runs the rest (and still saves).
- `--dry-run` does not save; `--json` prints every step's result.

```console
$ ewerk script status-led.jsonl --project "Status LED"
ok    design.place             R1 330
…
ok    design.route             3 routed, 0 unrouted
11 steps, 0 failed, project saved
```

See the [scripting cookbook](./cookbook) for complete scripts.

### `ewerk mcp`

```text
ewerk mcp [--project <folder>] [--no-autosave]
```

A [Model Context Protocol](https://modelcontextprotocol.io) server on standard
input and output (JSON-RPC 2.0, one message per line) for AI agents. It
offers tools to open and create projects, read and draw schematics, update,
place, route and check boards and generate outputs, plus `call_engine` for
any engine method; see [AI agents (MCP)](../guide/automation#ai-agents-mcp).

- Changes are saved after every tool call; `--no-autosave` keeps them in
  memory until the agent calls `save_project`.
- `--project` opens a project at the start.
- Tool failures (an unknown pin, a missing project) are returned as tool
  results with `isError`, so the agent can correct itself.
- Protocol versions 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05.

## Development tools

### `ewerk synth`

```text
ewerk synth <S|M|L|XL|channels|system|routing|power|rigidflex|datasheets> <dir> [--seed <n>] [--json]
```

Generates a synthetic, reproducible reference design (see
[Benchmarks](../development/benchmarks)). The same size and seed always
produce the same project. `channels` makes a small design with a sheet used
three times, to try out [channels](../guide/channels). `system` makes the
example [system](../guide/systems) _Station_: a carrier, a shield and a front
panel board with a header and a cable, and three mistakes for the check.
`routing` makes the _Routing demo_: a board with a BGA, a QFN with an
exposed pad, a pin header and capacitors, placed and connected but not
routed — to try the [fan-out](../guide/fanout), [bus routing](../guide/bus-routing)
and the [autorouter](../guide/autorouter). `power` makes the _Power demo_:
a connector feeding three ICs over `+5V` tracks of different widths and a
ground pour, for the [power distribution analysis](../guide/power-distribution).
`rigidflex` makes the _Rigid-flex demo_: two rigid parts joined by a
flexible strip with the inner layers ([rigid-flex boards](../guide/rigid-flex)).
`datasheets` writes
the two synthetic PDF datasheets of the [part generator](../guide/part-generator)
(`ew7021.pdf`, `ew4410.pdf`) into `dir`.

```console
$ ewerk synth M demo-m
Created synthetic M design: /home/lab/demo-m/Synthetic M.ewproj
500 symbols on 6 sheets, 500 footprints (2642 pads), 1000 nets, 20000 tracks, 2440 vias, 2 zones, 4 copper layers (247 ms)
```

### `ewerk bench`

```text
ewerk bench [--size S|M|L|XL] [--json]
```

Generates a design in a temporary folder and measures opening, saving and building the board scene
(best of three runs).

```console
$ ewerk bench --size L
L design: open 142 ms, save 304 ms, board scene 40 ms (587730 primitives) (best of 3)
```

The board scene is what the [2D view](../guide/viewer) gets from the engine
(see [`view.scene`](./engine-api#view-scene)).

### `ewerk info`

```console
$ ewerk info
ElectronicWerk Engine 0.2.0
Target:  linux-x86_64
Threads: 16
Build:   release
```

With `--json`, the same information is printed as JSON.

## Exit codes

| Code | Meaning                                                                                               |
| ---- | ----------------------------------------------------------------------------------------------------- |
| `0`  | Success                                                                                               |
| `1`  | A check found errors: project validation, ERC, DRC, import findings, a failed output or a script step |
| `2`  | Wrong command-line usage (unknown command or option, invalid value)                                   |
| `3`  | The command could not run: an engine error (unknown part, missing project, …), a file or JSON problem |

Before version 0.13, errors of the third kind also had the exit code `1`.

## Using `ewerk` in scripts

```sh
# Fail a CI job if the project has errors.
ewerk project validate hardware/ || exit 1

# Read values with jq.
ewerk project info hardware/ --json | jq -r '.documents[] | select(.kind=="pcb") | .stats.copperLayers'
```
