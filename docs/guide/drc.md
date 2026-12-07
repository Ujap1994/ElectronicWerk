# Design rules check

The design rules check (DRC) compares the board with its
[design rules](./design-rules) and with the schematic: copper too close to
other copper, shorts, tracks that are too thin, vias and holes that are too
small, copper near the board edge, items outside the board or in keep-out
areas, overlapping courtyards, silkscreen on pads, connections still to
route, parts that differ from the schematic, and what a board house cannot
manufacture well ([manufacturability](#manufacturability)): acid traps,
copper slivers, narrow solder mask webs, holes too small for the board
thickness and tiny silkscreen text.

![The findings below the board](/screenshots/layout-drc-panel.png)

## Running the check

Click **Design rules check** (✓ in a circle) in the board toolbar or run
**Board: run the design rules check** from the command palette. The panel
opens below the board:

- The header counts **errors**, **warnings** and **unrouted** connections.
  The checkboxes show or hide errors, warnings and accepted findings.
- Every line names the problem with the items, nets and values involved,
  and the copper layer on the right. The values say where a limit comes
  from: `net class Power`, `rule HV spacing`, `board constraints`, `pad
clearance` or `zone clearance`.
- **Click a line** to zoom to the problem and select the objects concerned.
- Each finding is also marked on the board with a red (error) or yellow
  (warning) circle.

### Online check

With **Online** ticked (the default), the check runs again shortly after
every change: move a part, and the findings update a moment later. The
engine can check just the area of an edit and merge the result with the
previous report; on a board with 500 parts and 20,000 track segments this
takes about 20 ms. A full check of a board with 5,000 parts and 200,000
track segments takes about 1.5 seconds. Both are measured on every CI run.

## Accepting findings

Some findings are intended — a net tie, a test point under a part, a
deliberate copper bridge. Click the eye button at the start of the line to
**accept** the finding: it disappears from the list and the counts, but is
remembered with the board. **Accepted (n)** shows them again (dimmed), and
the eye button on an accepted finding reports it again.

A finding is recognised by its check, the objects involved and the layer, so
it stays accepted as long as these stay the same; when you move one of the
objects far enough to change the finding, it comes back.

## What is checked

| Code                   | Default | Reported when                                                                                                                                                                   |
| ---------------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `short`                | Error   | Copper of two different nets touches.                                                                                                                                           |
| `clearance`            | Error   | Copper of different nets (or without a net) is closer than the clearance of the [rules](./design-rules).                                                                        |
| `creepage`             | Error   | The path along the board surface between two copper items on an outer layer — around slots, cut-outs and non-plated holes — is shorter than a [creepage rule](./creepage) asks. |
| `unrouted`             | Error   | Pads of one net are not connected by copper. One finding per missing connection of the ratsnest.                                                                                |
| `track-width`          | Error   | A track is thinner than its minimum, or wider than a custom maximum.                                                                                                            |
| `track-current`        | Error   | A track gets warmer than the allowed temperature rise with the current of its net class or custom rule ([current capacity](./design-rules#current-capacity), IPC-2152).         |
| `via-diameter`         | Error   | A via is smaller than the minimum diameter.                                                                                                                                     |
| `via-drill`            | Error   | A via drill is smaller than the minimum.                                                                                                                                        |
| `annular-ring`         | Error   | The copper ring around a via or plated hole is narrower than the minimum.                                                                                                       |
| `via-type`             | Error   | A blind, buried or microvia, but the [design rules](./design-rules#board-minimums) do not allow its type.                                                                       |
| `via-layers`           | Error   | A via ends on a layer the board does not have, connects a layer with itself, or is a microvia whose layers are not neighbours.                                                  |
| `via-in-pad`           | Warning | A via lies in an SMD pad and is not [filled and capped](./padstacks-and-via-filling#vias-in-pads) (IPC-4761 type VII): solder would run into the hole.                          |
| `impedance`            | Warning | A track of a net class with an [impedance profile](./impedance) misses the target impedance on its layer by more than the tolerance.                                            |
| `pair-gap`             | Warning | Two coupled tracks of a [differential pair](./routing#differential-pairs) whose class has a differential impedance profile are not at the profile's gap (± 10 %).               |
| `pair-skew`            | Warning | The two nets of a [differential pair](./routing#differential-pairs) differ in length by more than the **max. skew** of their class ([length matching](./lengths)).              |
| `length-match`         | Warning | A net of a [length group](./lengths) is more than the group's tolerance shorter than its longest net.                                                                           |
| `hole-size`            | Error   | A pad hole is smaller than the minimum.                                                                                                                                         |
| `hole-to-hole`         | Error   | Two holes are closer than the minimum distance.                                                                                                                                 |
| `copper-to-edge`       | Error   | Copper comes closer to the board edge than allowed (edge-connector pads are left out).                                                                                          |
| `no-outline`           | Error   | The board has no outline.                                                                                                                                                       |
| `outline-open`         | Error   | Outline lines do not close (ends more than 10 µm apart).                                                                                                                        |
| `outside-board`        | Error   | A footprint, track or via lies outside the board.                                                                                                                               |
| `keepout`              | Error   | An item lies in a keep-out area that forbids it.                                                                                                                                |
| `flex-layer`           | Error   | Copper in a [flexible part](./rigid-flex) on a layer the flexible part does not have.                                                                                           |
| `flex-hole`            | Warning | A via or through-hole pad in a flexible part.                                                                                                                                   |
| `flex-part`            | Warning | A part on a flexible part.                                                                                                                                                      |
| `flex-corner`          | Warning | Two straight tracks meet in a corner inside a flexible part.                                                                                                                    |
| `flex-transition`      | Warning | A pad or via closer than 1 mm to the edge of a flexible part.                                                                                                                   |
| `courtyard-overlap`    | Error   | The courtyards of two footprints on the same side overlap.                                                                                                                      |
| `silk-over-pad`        | Warning | A silkscreen line lies on a pad with a solder mask opening; it would be printed onto solder.                                                                                    |
| `silk-text`            | Warning | A silkscreen text is lower than the minimum height ([manufacturability](#manufacturability)).                                                                                   |
| `acid-trap`            | Warning | Tracks of one net meet at less than 90° ([manufacturability](#manufacturability)).                                                                                              |
| `copper-sliver`        | Warning | A copper pour has a part narrower than the minimum track width ([manufacturability](#manufacturability)).                                                                       |
| `mask-web`             | Warning | The solder mask between two pads of different nets is narrower than the minimum web ([manufacturability](#manufacturability)).                                                  |
| `drill-aspect`         | Warning | A plated hole is too small for the board thickness ([manufacturability](#manufacturability)).                                                                                   |
| `silk-width`           | Warning | A silkscreen line is thinner than the minimum.                                                                                                                                  |
| `dangling-track`       | Warning | A track end is connected to nothing.                                                                                                                                            |
| `dangling-via`         | Warning | A via connects fewer than two items.                                                                                                                                            |
| `zone-unfilled`        | Warning | A copper zone has no fill (fill it with Shift+B).                                                                                                                               |
| `duplicate-designator` | Error   | Two footprints have the same designator.                                                                                                                                        |
| `missing-footprint`    | Warning | A part of the schematic has no footprint on the board ([update the board](./schematic-to-board)).                                                                               |
| `extra-footprint`      | Warning | A footprint linked to the schematic has no part there any more.                                                                                                                 |
| `net-mismatch`         | Error   | A pad is on another net than its pin in the schematic.                                                                                                                          |
| `rule-error`           | Error   | A custom rule has a syntax error and is skipped.                                                                                                                                |
| `mechanical-collision` | Error   | A part or the board cuts into a body of the [enclosure](./enclosure).                                                                                                           |
| `mechanical-clearance` | Warning | A part or the board is closer to the enclosure than the minimum clearance.                                                                                                      |
| `mechanical-mounting`  | Warning | A boss of the enclosure and a mounting hole do not fit ([details](./enclosure#mounting-holes-and-bosses)).                                                                      |
| `mechanical-opening`   | Warning | A connector over the board edge has no opening in the enclosure.                                                                                                                |
| `mechanical-height`    | Warning | A part is taller than its [height area](./enclosure#keep-out-and-height-areas) allows.                                                                                          |

The severities can be changed in the **Checks** tab of the
[design rules](./design-rules#checks); a check set to **Ignore** does not
run. The settings button in the panel header opens that tab.

## Manufacturability

Five checks look at the board the way a board house does before it builds
it (design for manufacturing, DFM). They are warnings by default; their
limits are [board minimums](./design-rules#board-minimums), which a
[board maker's values](./design-rules#board-makers) can set in one step.

| Code            | Reported when                                                                                                                                                                                                                                                                                                |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `acid-trap`     | Two tracks of one net meet at less than 90°, at their ends or where one ends on the other. Etchant stays in the narrow wedge and eats into the copper. A pad or via on the joint fills the wedge and is fine. Route branches at 90° or 135°.                                                                 |
| `copper-sliver` | A copper pour has a part narrower than the minimum track width (an opening of the fill by half that width leaves it out). Slivers can lift off the board and short other copper. Pours filled by ElectronicWerk with their own minimum width have none; imported fills and fills with a smaller minimum can. |
| `mask-web`      | The solder mask between the openings of two pads of different nets is narrower than the **Solder mask web** minimum (the openings are the pads grown by their mask margin). The board house leaves such a web out, and the pads can bridge when soldered.                                                    |
| `drill-aspect`  | A plated hole is so small that the board thickness divided by its drill exceeds the **Max. aspect ratio**; blind, buried and microvias are not counted.                                                                                                                                                      |
| `silk-text`     | A silkscreen text is lower than the **Silkscreen text height** minimum and will not be legible.                                                                                                                                                                                                              |

Board makers add their own mask expansion to the openings; with a large
expansion, check the webs of fine-pitch parts with the maker's values.

## Keep-out areas

A keep-out area forbids tracks, vias, pads, parts or pours on its layers,
as its settings say. Keep-out areas are drawn on the board as
[zones](./zones), or come with a part: a footprint can carry its own (the
area under the antenna of a radio module, for example; the [KiCad
import](./import-kicad#keep-out-areas-and-net-ties-of-footprints) brings
them over). The area of a part moves, turns and changes sides with the
part, and the part's own pads may lie in it; a finding names the part and
the area (**U3 Antenna**).

## Net ties

A net tie joins two nets on purpose at one point: a star point of two
grounds, the sense lines at a current shunt. Its footprint has pads of
both nets right next to each other and copper between them. The pads of a
[net tie group](./footprint-editor#net-ties) may touch: the check reports
no short and no clearance between them. Everything else stays checked:
a track of one net that comes too close to a pad of the other net is a
finding as usual.

## How distances are measured

Every piece of copper is described exactly: a via is a disc, a track a
stadium (a segment with round ends), a round-rectangle pad a rectangle with
rounded corners, a custom pad or zone fill a polygon. Distances between
these shapes are exact, not sampled. Arc tracks and curved outlines are
divided into short segments with an error below 1 µm.

Measured values within 0.5 µm of a limit count as passing, so rounding in
generated geometry (a freshly filled zone, for example) never appears as a
violation.

## Compared with KiCad

The check was compared with KiCad 10's DRC on the KiCad example project
used in the tests: both find the same shorts, clearance violations and
unconnected items. KiCad has some checks that ElectronicWerk does not have
yet: hole clearance to copper of other nets, starved thermal reliefs and
footprints that differ from their library. ElectronicWerk checks some that
KiCad does not: acid traps, copper slivers, the aspect ratio of plated
holes and the current capacity of tracks.
