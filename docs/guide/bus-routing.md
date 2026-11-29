# Bus routing

A **bus** is a group of tracks that run side by side: the data and address
lines between a processor and its memory, the pins of a connector, a
parallel interface. The bus tool (**7**) routes all of them at once, as one
route, with the spacing their nets need.

![A bus of six tracks from the BGA to the QFN](/screenshots/bus-routing.png)

## Routing a bus

1. Press **7** (or pick **Route bus** in the tool column) and choose the
   copper layer.
2. **Click the pads** (or track ends) where the tracks begin, one after
   another. Each start gets a ring; a second click on a start takes it away
   again. The status line counts the starts.
3. **Click into free space** to start routing. All tracks follow the
   cursor together.
4. **Click** to fix the bus so far; it goes on from there. **/** swaps the
   corner of the live path.
5. **Click a pad of one of the nets** at the far end: every track ends on
   the nearest pad of its own net there, and the bus is finished. Or finish
   anywhere with a **double-click** or **Enter**.

The whole bus is one undo step (`route`). **Backspace** takes back the last
fixed piece (or, while collecting, the last start); **Esc** ends the bus —
fixed pieces go into the board — and a second **Esc** returns to the select
tool.

![The finished bus](/screenshots/bus-result.png)

## How the tracks are placed

- **Spacing.** The tracks run at the largest clearance between their nets
  (from the [design rules](./design-rules)), with the width of the first
  net's class. The status line shows both:
  `Routing a bus of 6 tracks · 0.200 mm, spacing 0.150 mm · 45° bends`.
- **Order.** The tracks take their lanes in the order of their starts across
  the bus, so they never cross.
- **Leaving the pads.** Where the starts are a row of pads (a connector, the
  side of an IC), the tracks first run straight out of the row until they
  can turn onto their lanes at 45° without touching the neighbouring pads.
- **Corners.** Every bend is 45° (or 90° when you
  [allow right angles](./routing#corners)); the outer tracks keep
  their spacing around the bend.
- **Rules.** The bus goes around copper of other nets like a single wide
  track. Where a track would break a rule — against the board or against
  another track of the bus — the bus stops short of the cursor.

A bus stays on its layer: finish it, then change the layer of each track
with a via ([routing tool](./routing#vias-and-layer-changes)).

## For scripts and AI agents

[`pcb.routeBus`](../reference/engine-api#pcb-routebus) computes the bus for
a target; [`pcb.addTracks`](../reference/engine-api#pcb-routestart-pcb-route-pcb-addtracks) with
`bus` puts all its tracks in as one step.
