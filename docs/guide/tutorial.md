# Your first board

This tutorial takes you from an empty project to the files a board maker
needs. The circuit is the classic first board: a red LED with its resistor,
powered through a two-pin header. On the way you meet every main tool —
the part catalog, the schematic editor, the board update, routing, copper
zones, the autorouter, both checks, the 3D view and the output job.

It takes about fifteen minutes. You need ElectronicWerk and its
[base library](./library#setting-up-the-library).

## Watch it first

The three videos show every step of this page at a pace you can follow,
with the keys that are pressed.

<video controls preload="metadata" width="100%" src="/videos/tutorial-schematic.webm" title="Part 1: drawing the schematic"></video>

_Part 1 (1:45): the project, the parts from the catalog, wires, power
ports and the electrical rules check._

<video controls preload="metadata" width="100%" src="/videos/tutorial-board.webm" title="Part 2: laying out the board"></video>

_Part 2 (1:05): the board update, placing, a track by hand, a ground zone,
the autorouter and the design rules check._

<video controls preload="metadata" width="100%" src="/videos/tutorial-outputs.webm" title="Part 3: 3D view and manufacturing files"></video>

_Part 3 (0:20): the 3D view, the Gerber and drill files and the Gerber
viewer._

## 1. Create the project

On the start screen, click **New project**. Give it a name (`LED board`),
click **Next**, pick **2-layer board** and click **Next** again. Make the
board 30 × 20 mm and click **Create project**.

![The board step of the new project wizard: 30 × 20 mm, two layers](/screenshots/tutorial-board-size.png)

The project tree on the left now holds a schematic (**Root**), the board,
a project library, the design rules and an output job. See
[Projects](./projects) for everything the wizard can set.

## 2. Open the schematic

Double-click **Root** in the project tree. On an empty sheet the
[guide](./schematic-editor#the-guide-for-a-first-schematic) lists the first
steps; close it with its **×** when you know them. Zoom in with the mouse
wheel where the circuit goes.

## 3. Place the parts

Parts come from the [part catalog](./library#the-part-catalog): click the
library button in the project toolbar. A part of the catalog is a symbol
**and** a package, so the board knows its footprint later.

1. **Connectors**, search `Conn_01x02_Pin`, pick **Conn_01x02_Pin**. The package list offers the common 2.54 mm pin
   header first.
2. **Passive parts → Resistors**, pick **R** and choose the package
   **R_0805_2012Metric**.
3. **Discrete semiconductors**, search `LED`, pick **LED** with
   **LED_0805_2012Metric**.

![The catalog: a resistor with its 0805 package and the footprint preview](/screenshots/tutorial-catalog.png)

Click **Place in schematic**: the catalog closes and the part hangs at the
pointer.
Press <kbd>R</kbd> to turn it (the resistor once, the LED twice so that its
anode points left), click to place it, and <kbd>Esc</kbd> to stop. Type the
value into the **Properties** panel: `Supply`, `330` and `red`.

::: tip Why 330 Ω?
At 5 V, a red LED drops about 2 V, which leaves 3 V across the resistor:
3 V / 330 Ω ≈ 9 mA, a good brightness for an indicator.
:::

## 4. Draw the wires

Press <kbd>W</kbd> and click a pin end; click the pin end it connects to.
A wire that ends on a pin ends by itself. Draw one from pin 1 of `J1` to the
resistor and one from the resistor to the anode of the LED.

From pin 2 of `J1`, draw a short wire down to an empty spot. A wire that
ends in the open ends with <kbd>Enter</kbd> (or a double-click).

## 5. Add the supply

Press <kbd>P</kbd>, click a pin or wire end and type the net name: `+5V` on
pin 1 of `J1`, `GND` at the end of the short wire and `GND` on the cathode
of the LED. Power ports with the same name are connected everywhere in the
project, without a wire between them.

## 6. Check the schematic

Click the **check** button (✓) in the view toolbar. The
[electrical rules check](./erc) lists open pins, pins of different nets
that touch and drivers that fight. This circuit has none:

![The finished schematic with the electrical rules check: no problems](/screenshots/tutorial-schematic.png)

Click **Save** in the project toolbar (<kbd>Ctrl</kbd>/<kbd>Cmd</kbd>+<kbd>S</kbd>).

## 7. Bring the parts to the board

Double-click the board in the project tree. A new board opens with
[its guide](./layout-editor#the-guide-for-a-first-board) at the top right:
the steps of this page from here on, each ticked off when it is done. Close
it with its **×** (**Tools → Your first board** brings it back), then click
**Update from the schematic** in the board toolbar. The dialog lists what the
update does: three nets and three footprints.

![The board update: three nets and three footprints to add](/screenshots/tutorial-update.png)

Click **Apply**. The new parts wait below the board outline, selected.
See [Schematic and board](./schematic-to-board) for every kind of change.

## 8. Place the parts

Press <kbd>Esc</kbd> so the selection lets go, then drag each part onto the
board: the header on the left, the resistor in the middle, the LED on the
right. (On a bigger board, right-click empty space and choose **Arrange the
parts on the board** first: connected parts land next to each other.) Select the LED and press <kbd>R</kbd> twice so its anode faces the
resistor. The thin dashed lines — the **ratsnest** — show the connections
that are still to be routed.

![The parts on the board, with the ratsnest](/screenshots/tutorial-placed.png)

## 9. Route the supply

Press <kbd>X</kbd>, click pad 1 of the header and move the pointer to the
left pad of the resistor. The track bends at 45° and walks around copper of
other nets; a click on the pad ends it there. Press <kbd>Esc</kbd> twice to
go back to the select tool. [Routing tracks](./routing) explains widths,
vias and the other modes.

![Routing from the header to the resistor](/screenshots/tutorial-routing.png)

## 10. Pour ground

Press <kbd>Z</kbd> and click the four corners of the board; <kbd>Enter</kbd>
closes the zone and opens its settings. Choose the net **GND**, tick
**Bottom copper** as well and click **Save**. **Fill all zones** in the
board toolbar pours the copper: every pad of `GND` connects to it through thermal
reliefs, so ground needs no tracks at all.

![The zone settings: ground on both copper layers](/screenshots/tutorial-zone.png)

See [Copper zones and keep-outs](./zones) for priorities, clearances and
hatched fills.

## 11. Route the rest

Click **Autorouter** in the board toolbar and **Start routing**. The
[built-in autorouter](./autorouter) routes the connection from the resistor
to the LED; **Apply** puts it into the board. Fill the zones again, so the
copper makes room for the new track.

## 12. Check the board

Click the **design rules check** (✓) in the board toolbar. It checks
clearances, widths, holes, the board edge, the silkscreen and whether every
connection is routed — here: no errors, no warnings, nothing unrouted.

![The routed board with the design rules check: no problems](/screenshots/tutorial-drc.png)

The [design rules](./design-rules) set what the check checks; presets for
common board makers fill them in for you.

## 13. Look at it in 3D

Click **Show the board in 3D** (the cube) in the view toolbar. The
[3D view](./view-3d) shows the board
with the models of its parts and follows every edit.

![The finished board in the 3D view](/screenshots/tutorial-3d.png)

## 14. Make the files for the board maker

Click **Outputs** in the project toolbar and **Generate all**. The output
job writes the Gerber and drill files, a drill map, the fabrication drawing,
the bill of materials, the pick-and-place file, a netlist and a PDF of the
schematic — and a ZIP of the files a board maker asks for.

![The output job after Generate all](/screenshots/tutorial-outputs.png)

**Gerber viewer** opens the generated files as the board maker will read
them. Upload the ZIP to your board maker — see
[Ordering boards](./ordering).

![The generated Gerber files in the Gerber viewer](/screenshots/tutorial-gerbers.png)

## What next

- [Drawing schematics](./schematic-editor) and
  [the layout editor](./layout-editor) cover every tool in depth.
- [Importing KiCad projects](./import-kicad) brings existing designs over.
- [Keyboard shortcuts](./keyboard-shortcuts) lists every key; you can change
  them in the settings.
- [Scripts and AI agents](./automation) build the same board from the
  terminal.
