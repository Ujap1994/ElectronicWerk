# Gerber files to a board

When only the manufacturing files of a board are left — an old product, a
board from someone else, a design whose CAD files are lost — ElectronicWerk
builds an **editable board** from them: Gerber files, Excellon drill files
and, if there is one, the IPC-D-356 netlist for the electrical test. The
result is a new project with real tracks, pads, vias, zones and nets that
you can change, check and send to the board maker again.

For a drawing to trace over instead, see
[Gerber files as a reference](./gerber-reference).

![A board built from Gerber files](/screenshots/gerber-import-board.png)

## Importing

1. On the start screen choose **Import Gerber files** (or **File → Import
   Gerber Files…**, or **Import Gerber files as a board** in the
   [command palette](./command-palette)). A project that is open is closed
   first.
2. Choose the files: Gerber files, drill files and the netlist, or a
   **ZIP archive** as board makers get it — ElectronicWerk reads the files
   inside.
3. Check the list. Every file shows its kind (Gerber, Excellon, IPC-D-356)
   and what it is **used as**. ElectronicWerk suggests the role from the
   X2 file function in the file (`Copper,L1,Top`, `Soldermask,Bot`, …), else
   from the file name: the extensions of Altium and Protel (`.GTL`, `.GBL`,
   `.G1`, `.GTS`, `.GKO`, `.GM1`, …), KiCad's names (`-F_Cu`, `-In1_Cu`,
   `-B_Mask`, `-Edge_Cuts`) and Eagle's (`.cmp`, `.sol`, `.stc`, `.plc`,
   `.dim`). Change a role where the guess is wrong; files that are **Not
   used** are left out (job files, drawings, read-me files).
4. Give the project a name and a location and choose **Build board**.

![The Gerber import dialog](/screenshots/gerber-import-dialog.png)

At least one copper layer is needed. The copper layers are stacked in the
order top, inner layers by number, bottom; three copper files make a board
of four layers with one empty inner layer.

## What the board holds

| From the files                                                          | On the board                                                                                     |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Draws with a round aperture on a copper layer                           | **Tracks** of that width (arcs stay arcs)                                                        |
| Flashes on a copper layer                                               | **Pads**: round, oval, rectangular, rounded rectangles, or custom outlines for any other shape   |
| A plated hole with copper on it                                         | A **via** or a **through-hole pad** (see below)                                                  |
| A hole that is not plated                                               | A **mounting hole** (H1, H2, …)                                                                  |
| Copper regions (pours, planes, large areas)                             | **Zones** on their layer, filled exactly as in the files                                         |
| Openings in the solder mask and the paste over pads                     | The **mask and paste margins** of these pads; pads without an opening are covered by solder mask |
| Other solder mask and paste openings, silkscreen, the outline           | **Drawings** on these layers, the outline as the board outline                                   |
| Copper that touches — on a layer, and from layer to layer through holes | **Nets**                                                                                         |

### Vias or through-hole pads

A plated hole becomes a **via** when the files say so — the X2 aperture
function `ViaPad` of its copper, the `ViaDrill` function of its drill tool,
or a `VIA` record in the IPC-D-356 netlist. It becomes a **through-hole
pad** when its copper belongs to a part (`ComponentPad`, a `.P` pin
attribute, a pin in the netlist). Without any of this, small round copper
(a hole up to 0.6 mm in copper up to 1.3 mm) is a via, anything else a pad.
A pad of a part with a via in it keeps its own pad.

### Parts and net names

Gerber X2 files, as KiCad, Altium and ElectronicWerk write them, name the
part and pin of every pad and the net of every piece of copper. The pads of
a part then become one footprint with its designator (`U1`, `R3`) and pad
numbers, and the nets keep their names.

Plain Gerber files (RS-274X without attributes) name nothing. Add the
board's **IPC-D-356 netlist** (`.ipc`, `.d356`): its records give each pad
its part, pin and net. Without either, every pad becomes a part of its own
(P1, P2, …) and each net is named after its first pad, the way KiCad names
nets without a name (`Net-(P4-Pad1)`).

Copper that connects nets of different names in the files is a short; the
report lists them, and the [design rules check](./drc) shows where.

## The report

After the import a summary shows what the board holds and notes on
anything that needs a look. The same report is saved in the project folder
as `gerber-import-report.md`, with the role of every file.

![The report of a Gerber import](/screenshots/gerber-import-report.png)

| Note                                   | Meaning                                                                                                               |
| -------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| No drill file                          | Vias and through-hole pads could not be told from surface pads; every pad is a surface pad.                           |
| No outline file / the outline is empty | The outline is a rectangle 1 mm around the copper; draw the real outline in the [layout editor](./layout-editor).     |
| Draws with non-round apertures         | Old files paint copper with rectangular pens; these strokes became copper areas (zones).                              |
| Shorts                                 | Copper joins nets of different names. Often on purpose (a net tie), else an error in the files.                       |
| Nets named after their first pad       | The files name no nets: add the IPC-D-356 netlist for the real names.                                                 |
| Pads that belong to no part            | They became parts of one pad: add the netlist or use [groups](./selecting-and-editing#groups) to keep parts together. |
| Vias with openings in the solder mask  | The board's own outputs tent vias unless switched off in the [Gerber output](./gerber-drill#gerber-files).            |

The board is moved so that the lower left corner of its outline lies at
0, 0.

## What to do next

- Run the [design rules check](./drc) and look at the shorts and clearances.
- Fill the zones again (**Fill all zones**) if you change copper near them; until
  then they keep the copper of the files.
- Give the parts their values and footprints from the library: the
  footprints of the import have only pads, no silkscreen of their own (the
  silkscreen is a drawing of the board).
- There is no schematic: the nets are the board's. Draw a schematic and
  [update the board from it](./schematic-to-board), or keep working on the board
  alone.

## On the command line

`ewerk import gerber <dir> <files…>` builds the board into a new project
folder; `--role FILE=ROLE` changes a role, `--dry-run` only lists the files
and their roles. See the [command-line reference](../reference/cli#ewerk-import-gerber).

## How it is checked

- The Gerber, drill and IPC-D-356 files ElectronicWerk writes for a test
  board with every kind of pad, arcs, slots, zones and parts on the bottom
  are read back into a board: tracks, vias and pads are the same, every pad
  is in its net again, and the copper is the same pixel by pixel.
- KiCad 10's files of an example board become a board with the same parts,
  pads, tracks, vias and nets; plotted again, its copper matches KiCad's.
  The shorts the import reports are the ones the original board has.
