# Rigid-flex boards

A **rigid-flex board** is one board with stiff parts that carry the
components and **flexible parts** that bend — a cable built into the board.
The flexible parts are made of thin polyimide and usually have fewer
copper layers than the rigid parts: a four-layer board often runs its
inner layers through the flexible part and stops the outer layers at its
edge.

In ElectronicWerk a flexible part is an area on the board with the copper
layers it has and its thickness. The design rules check knows what does
not belong there, pours stop at it, and the 3D view shows it thin.

![A rigid-flex board: two rigid parts joined by a flexible strip (hatched), the signals on the inner layers](/screenshots/rigidflex-board.png)

The pictures show the demo board made with `ewerk synth rigidflex`: two
rigid parts with a six-pin header each, joined by a strip that has only the
two inner layers of the four-layer board.

## Drawing a flexible part

1. Draw the board outline as usual — the flexible part is part of the
   board, often narrower than the rigid parts.
2. Choose **Tools → Flexible part…** and click the corners of the flexible
   area; a double click or <kbd>Enter</kbd> closes it.
3. The dialog sets what the flexible part is:

![The settings of a flexible part: its copper layers and thickness](/screenshots/rigidflex-dialog.png)

| Setting                                | Meaning                                                                                                              |
| -------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| **Name**                               | Shown in the findings of the design rules check                                                                      |
| **Copper layers of the flexible part** | The layers that run through it. A new flexible part has the inner layers of the board (or all of a two-layer board). |
| **Thickness of the flexible part**     | Polyimide, copper and coverlay together (0.12 mm by default, a common two-layer flex)                                |

A flexible part is shown hatched on the layer **Flexible parts** of the
layer list. Double-click it to change it; it moves, turns and is deleted
like a zone.

## What the design rules check looks at

| Check             | Severity | What it finds                                                                                                                      |
| ----------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `flex-layer`      | Error    | Copper (tracks, pads, vias, zones) in a flexible part on a layer the flexible part does not have                                   |
| `flex-hole`       | Warning  | A via or through-hole pad in a flexible part: holes crack when it bends                                                            |
| `flex-part`       | Warning  | A part on a flexible part (it needs a stiffener)                                                                                   |
| `flex-corner`     | Warning  | Two straight tracks meeting in a corner inside a flexible part: use arcs or [rounded corners](./arc-tracks) there                  |
| `flex-transition` | Warning  | A pad or via closer than 1 mm to the edge of a flexible part, where the rigid part ends and the copper is stressed most (IPC-2223) |

![A flexible part drawn over a header: the pads on the outer layers, the holes and the part itself are found](/screenshots/rigidflex-drc.png)

The severities can be changed in the design rules like those of every
other check.

## Copper zones

Pours stop at a flexible part on every layer the flexible part does not
have, keeping the zone's clearance to it — fill the zones after drawing or
changing a flexible part (<kbd>Shift</kbd>+<kbd>B</kbd>). On the layers the
flexible part has, a pour runs through it like anywhere else (often a
hatched pour is preferred there, see [copper zones](./zones)).

## 3D view

The [3D view](./view-3d) shows a flexible part as a thin strip of polyimide
in the middle of the board, with the copper of its layers on its faces (the
first of its layers on top, the last below). Inner layers are shown with
**Inner layers** in the view's layer menu. The 3D view and the STEP and GLB
export show the board flat; bending it is not shown.

![The demo board in 3D: the strip between the rigid parts is thin](/screenshots/rigidflex-3d.png)

## Manufacturing

The Gerber files, drill files and the other outputs are made as for any
board. Tell the board maker which areas are flexible and which layers they
have — the flexible parts are not part of the Gerber standard; a note on
the [fabrication drawing](./fabrication-drawing) or a separate drawing of
the outline layer does it. The KiCad export leaves flexible parts out.
