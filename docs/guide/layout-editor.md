# The layout editor

A board opens in the layout editor: the same 2D view you know from
[viewing boards](./viewer), with tools to place footprints, route tracks,
draw copper zones and keep-out areas, and to check the board against its
design rules while you work.

![The layout editor with the online design rules check and the ratsnest](/screenshots/layout-editor.png)

The editor is built for the usual way of designing a board:

1. Draw the schematic and check it with the [ERC](./erc).
2. [Update the board from the schematic](./schematic-to-board): the parts
   arrive below the board outline, with their pads connected to the nets.
3. [Set up the board](./board-setup): pick a preset for your board maker,
   check the layer stack-up and draw or import the outline.
4. Place the footprints — by hand, or let
   [Arrange the parts on the board](#arranging-parts) put them in rows first.
   The **ratsnest** (thin dashed lines) shows the connections still to make.
5. [Route the tracks](./routing) and [pour copper zones](./zones).
6. Fix what the [design rules check](./drc) reports until it is clean.

## The screen

| Area                   | What it holds                                                                                                                                                                                                                                                                                         |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **View toolbar** (top) | Zoom, fit, box and lasso selection, the **active copper layer**, while a routing tool is active the router's options ([corners](./routing#_45°-and-90°-corners), arcs, walk around or shove, via type), edit actions, the main board commands, the **Tools** menu, high contrast and the bottom view. |
| **Tools** (left)       | The layout tools, one column (see below).                                                                                                                                                                                                                                                             |
| **Board**              | The drawing. Previews of the tool in use, the ratsnest and the markers of the design rules check are drawn over it.                                                                                                                                                                                   |
| **DRC panel** (bottom) | The findings of the [design rules check](./drc), opened with the check button.                                                                                                                                                                                                                        |
| **Layers** (right)     | Visibility, opacity and the active layer of every board layer, as in the [viewer](./viewer#layers).                                                                                                                                                                                                   |
| **Properties** (right) | The selected object: its details, and fields to edit footprints, tracks, vias and texts ([below](#editing-in-the-properties-panel)).                                                                                                                                                                  |
| **Hint bar**           | At the bottom of the board: what the tool in use expects next, in full. It never takes a click.                                                                                                                                                                                                       |
| **Guide** (right)      | On a new board: [the guide for a first board](#the-guide-for-a-first-board).                                                                                                                                                                                                                          |
| **Status line**        | Cursor position, the object under the cursor, the net and width while routing, the grid and the zoom.                                                                                                                                                                                                 |

![The layout tools](/screenshots/layout-tools.png)

## Tools

Pick a tool in the column on the left or with its key. **Esc** ends what is
in progress, and a second **Esc** returns to the select tool. After a route
the hint bar says so in colour — _Route ended · click starts the next one ·
Esc again: back to the select tool_ — so you can draw the next track right
away or leave the tool.

| Tool                        | Key     | What it does                                                                                                                |
| --------------------------- | ------- | --------------------------------------------------------------------------------------------------------------------------- |
| **Select**                  | S       | Click to select, drag to move. Dragging a single track keeps it connected (see [dragging](./routing#dragging-tracks)).      |
| **Place footprint**         | A       | Opens the footprint chooser; each click places the chosen footprint. **R** turns the next one.                              |
| **Route tracks**            | X       | [Interactive routing](./routing) from a pad, track or via. The route walks around copper of other nets.                     |
| **Route differential pair** | 6       | Routes both nets of a [differential pair](./routing#differential-pairs) together at the gap of their class.                 |
| **Route bus**               | 7       | Routes the tracks of several nets together, side by side ([bus routing](./bus-routing)).                                    |
| **Place via**               | V       | Each click places a via. It takes the net of the copper below the click and the sizes of that net's class.                  |
| **Copper zone**             | Z       | Click the corners of a [copper zone](./zones); **Enter** or a double-click closes it and opens its settings.                |
| **Keep-out area**           | K       | Click the corners of an area where tracks, vias, pads, zones or footprints are not allowed.                                 |
| **Board outline**           | O       | Two clicks draw a rectangular outline. **/** switches to polygon outlines (click the corners, **Enter** closes).            |
| **Text**                    | T       | Click where a text goes and type it. It goes on the silkscreen of the side of the active layer (mirrored on the bottom).    |
| **Highlight net**           | N       | Click copper to highlight every pad, track, via and zone of its net. **`** highlights the net under the cursor in any tool. |
| **Dimension**               | Shift+D | [Dimensions and leaders](./dimensions): distances, radii, diameters and notes with an arrow.                                |
| **Room**                    | Shift+O | Draws a [room](./rooms): a named area for placing parts and for rules.                                                      |

## The active layer

The **layer selector** in the toolbar names the copper layer that new tracks,
zones and keep-out areas use. **Page Up** and **Page Down** step through the
copper layers. While routing, changing the layer places a via (see
[routing](./routing#vias-and-layer-changes)). Footprints placed while a
bottom layer is active go on the bottom side.

## Selecting and editing

Click an object to select it; **Shift**, **Ctrl/⌘** and box or lasso
selection work as in the [viewer](./viewer#selecting-objects). Clicking a pad
selects the pad (its details show in the properties panel); moving or
turning it moves or turns its footprint.

| Action                      | Key            | Toolbar                       |
| --------------------------- | -------------- | ----------------------------- |
| Move with the mouse         | drag           |                               |
| Move with the cursor        | M, then click  |                               |
| Drag a track (keeps joints) | D, then click  |                               |
| Turn by 90°                 | R / Shift+R    | Turn                          |
| Flip to the other side      | Shift+F        | Flip to the other side        |
| Lock / unlock               | L / Shift+L    | Lock                          |
| Copy, cut                   | Ctrl/⌘+C, X    | Context menu                  |
| Paste at the cursor         | Ctrl/⌘+V       | Context menu (empty space)    |
| Duplicate                   | Ctrl/⌘+D       | Context menu                  |
| Align and distribute        |                | Align and distribute (menu)   |
| Delete                      | Del, Backspace | Delete                        |
| Undo / redo                 | Ctrl/⌘+Z       | Undo, Redo in the project bar |

- **Flipping** puts footprints on the other side of the board: they are
  mirrored, their pads and graphics move to the layers of that side, and the
  rotation is mirrored too. Tracks change to the mirrored copper layer, and
  texts are mirrored. The mirror line is the vertical line through the
  middle of the selection.
- **Locked** objects stay where they are: moving, turning, flipping and
  deleting skip them. Lock connectors and mounting holes once they are
  placed.
- **Align and distribute** line up the selected footprints by their left,
  right, top or bottom edges or centres, or spread three or more footprints
  with equal gaps between them.
- **Alignment guides**: while you move parts with the mouse, a part whose
  edge or centre comes within a few pixels of the edge or centre of another
  part snaps to it, and a dashed magenta line shows the line they share —
  across the whole view, so parts far apart line up too. Move a little
  further to get away from it.

  ![A part snapped to the top edge of its neighbour](/screenshots/align-guides.png)

- **Copy and paste** works within a board and from one board to another
  (in this session). Tracks, vias and zones keep their nets; zones are
  poured again by the next fill. A pasted footprint becomes a part of the
  board alone — mounting holes, logos, test points: it gets the next free
  designator of its prefix (`H1` → `H3`), no link to the schematic and
  unconnected pads. Clicking a pad copies its footprint.

Every edit is one undo step, with a name in the **Undo** button (`move`,
`rotate`, `flip`, `route`, …).

### The context menu

A right click that does not move the view opens the **context menu** at the
pointer (dragging with the right button still moves the view). A part, pad,
track or via that is not selected yet is selected first; empty space clears
the selection. The menu key or <kbd>Shift</kbd>+<kbd>F10</kbd> opens it from
the keyboard.

![The context menu on empty space of the board](/screenshots/layout-context-menu.png)

| Right click on …       | The menu offers                                                                                                                                    |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| A selection            | Turn, flip to the other side, lock, unlock, highlight the net, arrange the selection on the board, group, cut, copy, duplicate, delete, zoom to it |
| Empty space            | Paste here, update from the schematic, arrange the parts on the board, place a footprint, route, copper zone, fill zones, autorouter, DRC, setup   |
| While a tool is active | Finish (a route, bus or shape), cancel, back to the select tool                                                                                    |

Each entry shows its key; **Keyboard shortcuts** (<kbd>?</kbd>) lists every
key of the editor.

For many objects at once — the [selection filter](./selecting-and-editing#the-selection-filter),
[select similar](./selecting-and-editing#select-similar),
[editing many objects](./selecting-and-editing#editing-many-objects-at-once)
and [groups](./selecting-and-editing#groups) (<kbd>Ctrl</kbd>/<kbd>⌘</kbd>+<kbd>G</kbd>) —
see [Selecting and editing many objects](./selecting-and-editing).

### Editing in the properties panel

With one footprint, track, via or board text selected, the properties panel
shows fields to change it:

![A footprint in the properties panel](/screenshots/layout-properties.png)

| Object    | Fields                                                                       |
| --------- | ---------------------------------------------------------------------------- |
| Footprint | Designator, value, rotation, side (with a flip button), locked               |
| Track     | Width, copper layer, locked                                                  |
| Via       | Diameter, drill, first and last layer, microvia, locked (see [vias](./vias)) |
| Text      | Text                                                                         |
| Zone      | Double-click the zone to open its [settings](./zones#zone-settings)          |

With several objects of one kind selected, the panel edits all of them in
one step (see [editing many objects](./selecting-and-editing#editing-many-objects-at-once)).
The panel also shows the [colour of the net](./nets#net-colours) of a track,
via, zone or pad.

Changes apply when you press **Enter** or leave the field. Designators and
values changed here can go back to the schematic with
[back annotation](./schematic-to-board#back-annotation).

## Placing footprints

Footprints normally come from the schematic: the
[board update](./schematic-to-board) places every part of the schematic
below the board, and you move them into place. Parts that exist only on the
board — mounting holes, fiducials, logos, test points — are placed with the
**Place footprint** tool (**A**): pick a footprint of the project libraries
in the chooser, then click on the board. They get designators `X1`, `X2`, …
which you can change in the properties panel.

### Swapping pins and gates

The schematic follows a swap in the same undo step, so the board update
afterwards finds nothing to change.

- **Gates**: right-click a part with equal units (the two op amps of an
  LM358, the four gates of a 74HC00) and choose **Swap gates…**: with two
  equal units they swap at once, with more the menu lists the pairs. In the
  schematic the placed units change their unit letters; on the board each pad
  takes the net of the same pin of the other unit.
- **Pins**: select two pads of one part (click one, <kbd>Shift</kbd>+click the
  other), right-click and choose **Swap the nets of these two pins** — for
  connector pins or the I/O of an FPGA, to untangle the routing. On the board
  the pads swap their nets; in the schematic the net labels, power ports and
  no-connect flags at the two pin ends change places. A pin with a wire at
  its end is not swapped (moving the wire would change more than two nets):
  give it a net label at the pin instead.

### Arranging parts

**Arrange the parts on the board** (in the **Tools** menu, in the context
menu on empty space, and in the command palette) puts every unlocked part
that lies outside the board outline onto the board, in rows from the top
left corner:

- Connected parts end up next to each other: the part with the most pads
  starts, then always the part with the most connections to those already
  placed. A net counts less the more pads it has, so `GND` and the supply
  nets do not pull everything together.
- Parts that are on the board already stay where they are; the rows go
  around them.
- What does not fit is listed in the message and stays where it was.

With parts selected, the context menu offers **Arrange the selection on the
board** for just those. It is a first placement to start from, one undo
step; the fine placement is yours.

### Placing designators

![Hidden designators placed beside their parts, with the message](/screenshots/place-designators.png)

On a dense board not every designator fits on the silkscreen; imported
boards often keep many of them hidden (only in the assembly drawing).
**Place designators** in the command palette gives every hidden designator a
place where it can be read — or, with parts selected, the designators of
those parts:

- the places are tried in a fixed order: inside the body when the part is
  large enough (a socket, a module), then above, below, left and right of
  it, at its corners, upright and turned by 90°, a little farther out each
  round — the first free place wins;
- a place is free when the text keeps 0.15 mm from every pad opening in the
  solder mask and every hole, does not touch a silkscreen line or another
  text, and lies inside the board, clear of its edge;
- small parts are placed first, because they have the fewest places; each
  new designator is an obstacle for the next, and shown designators stay
  where they are;
- the text keeps its size and is shown centred at its new place.

The message names the parts that found no free place; their designators
stay hidden and remain in the assembly drawing. The whole change is one
step to undo. On the command line,
[`ewerk board designators`](../reference/cli#ewerk-board-designators) does
the same. On a real four-layer board with almost 700 parts it placed 215 of
225 hidden designators.

## The ratsnest

Thin dashed lines connect pads of the same net that are not yet joined by
copper. They form the shortest tree between the separate pieces of each
net, so they always point to the nearest place to connect. Each finished
connection removes a line. The **ratsnest** button in the toolbar hides and
shows them; the number of open connections is in the summary of the
[DRC panel](./drc).

## Cross-probing

Select a symbol in the schematic, switch to the board, and its footprint is
selected there — and the other way round: select footprints on the board,
and their symbols are selected on their sheets. This works across tabs, so
you can keep both open and switch with a click. The **cross-probe** button
in the toolbar switches it off.

## The guide for a first board

A new board opens with **Your first board** at the top right: five steps
from the schematic to a checked board, each ticked off by itself when it is
done — the parts are on the board after the update, all of them lie inside
the outline, no ratsnest line is left, a copper zone exists, and the design
rules check finds no errors. Close it with its **×**; **Tools → Your first
board** (or the command palette) shows it again.

![The guide of a first board right after the board update: the parts wait below the outline](/screenshots/board-guide.png)

## Board commands

The buttons used all the time sit in the view toolbar. The others are in the
**Tools** menu at its end, with their names, in four groups: the board
(setup, the guide), placement, routing and imports.

![The Tools menu of the layout editor](/screenshots/layout-tools-menu.png)

| Command                                          | Where                                | Command palette                                                    |
| ------------------------------------------------ | ------------------------------------ | ------------------------------------------------------------------ |
| Update from the schematic                        | Toolbar                              | Board: update from the schematic                                   |
| Fill all zones (Shift+B)                         | Toolbar                              | Board: fill all zones                                              |
| Design rules check                               | Toolbar                              | Board: run the design rules check                                  |
| Design rules                                     | Toolbar                              | Board: design rules and net classes                                |
| [Autorouter](./autorouter)                       | Toolbar                              | Board: autorouter (built-in, or external through Specctra DSN/SES) |
| [Net inspector](./nets)                          | Toolbar (Nets)                       |                                                                    |
| Board setup                                      | Tools                                | Board: set up the board                                            |
| [Your first board](#the-guide-for-a-first-board) | Tools                                | Board: show or hide the guide of a first board                     |
| [Arrange the parts](#arranging-parts)            | Tools, context menu                  | Board: arrange the parts outside the outline on the board          |
| [Place designators](#placing-designators)        | Tools                                | Board: place hidden designators on the silkscreen                  |
| [Rooms from the sheets](./rooms)                 | Tools                                | Board: a room for the parts of each schematic sheet                |
| [Channels](./channels)                           | Tools                                | Board: copy the layout of a channel                                |
| [Fan-out](./fanout)                              | Tools                                | Board: fan out the pads of BGA and QFN parts                       |
| [Lengths](./lengths)                             | Tools                                | Board: lengths and length matching                                 |
| [Round corners](./arc-tracks)                    | Tools                                | Board: round the corners of tracks with arcs                       |
| [Teardrops](./teardrops)                         | Tools                                | Board: add or remove teardrops                                     |
| [Widen tracks](./routing#widening-tracks)        | Tools                                | Board: widen tracks to their net class width where there is room   |
| [Stitching vias](./stitching)                    | Tools                                | Board: stitching vias and via fences                               |
| Import a DXF drawing                             | Tools                                | Board: import a DXF drawing                                        |
| [Gerber reference](./gerber-reference)           | Tools                                | Board: import Gerber files as a reference drawing                  |
| [Logo or QR code](./logos-and-qr-codes)          | Tools                                | Board: add a logo or picture / Board: add a QR code                |
| Place a footprint                                | Place footprint (tool), context menu | Board: place a footprint                                           |

The [keyboard shortcuts](./keyboard-shortcuts#layout-editor) page lists all
keys of the layout editor.
