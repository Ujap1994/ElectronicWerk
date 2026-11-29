# Arc tracks and rounded corners

Tracks can bend with **arcs** instead of sharp corners. An arc replaces a
corner and touches both segments, so the track keeps its direction where
the arc begins and ends — the width stays the same around the bend and the
track looks smooth. Arcs are common in RF and fast designs, in flexible
boards and wherever a layout should look hand-drawn.

ElectronicWerk makes arcs in two ways:

- **Arc corners** while routing: the corners of every new route are rounded
  as you draw it.
- **Round corners** for tracks already on the board: the corners of the
  selected tracks, their nets or the whole board are rounded in one step —
  and arcs turn back into corners just as easily.

Arcs never break a rule: an arc that would come too close to copper of
another net gets a smaller radius, or the corner stays sharp.

## Arc corners while routing

Click **Arc corners** in the routing part of the board toolbar (the rounded
corner icon next to _Allow 90° corners_). A **Radius** field appears next to
it (default 1 mm). From now on every new route — tracks of the
[routing tool](./routing) (**X**) — rounds its corners:

![A route with arc corners: the preview follows the arcs](/screenshots/arcs-routing.png)

- The preview shows the arcs as you move the cursor, also at the corner
  between the fixed part of the route and the live path.
- The status line names the radius: _Routing GND · 0.250 mm · 45° bends
  rounded with 2.00 mm arcs_.
- When the route goes into the board (click on the target, double-click or
  **Enter**), the fixed segments on each layer are rounded as one path.
  Where the route changes layers with a via, each side is rounded on its
  own.

The radius is a wish: where the segments around a corner are short, the arc
gets as large as they allow (a corner may use up to half of a segment it
shares with the next corner, and the whole first and last segment). Where
an arc would come too close to other copper, the radius is halved, then
halved again; if that still breaks a rule, the corner stays sharp. Arcs are
never smaller than half the track width.

The setting (on or off, and the radius) is remembered on this computer.
Arcs work with both [routers](./routing#push-and-shove) (walkaround and push
and shove); the [45° rule](./routing#corners) still decides the
shape of the route before its corners are rounded. Differential pairs keep
their mitred corners.

## Rounding the corners of routed tracks

**Round corners** in the board toolbar (or **Board: round the corners of
tracks with arcs** in the [command palette](./command-palette)) rounds
tracks that are already on the board:

![The Round corners dialog](/screenshots/round-corners-dialog.png)

| Setting    | Meaning                                                                                                                                               |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Tracks** | _The selected tracks_ (the default when tracks are selected), _Every track of the selected nets_ (one track is enough) or _Every track of the board_. |
| **Radius** | The radius of the arcs.                                                                                                                               |

The line below the settings tells you what will happen before anything
changes: how many corners get the radius, how many a smaller one and how
many have no room for an arc. **Round corners** applies it as one undo step;
the new tracks are selected.

![The blinky board after rounding every corner with 1 mm arcs](/screenshots/arcs-result.png)

What counts as a corner:

- Tracks of the same net, layer and width that meet end to end are rounded
  as one path. A corner between them is rounded only where **nothing else**
  is: a pad, a via or a third track at the joint (a T-junction) keeps the
  corner sharp, so connections never move.
- Locked tracks and existing arcs are left alone.
- With _The selected tracks_ only the selected tracks are joined: a corner
  between a selected and an unselected track stays.

**Turn arcs into corners** does the opposite: every arc among the chosen
tracks becomes two straight tracks that meet where the arc's tangents cross
— the corner the arc rounded. Arcs of half a circle or more stay.

## In the files and outputs

Arc tracks are stored as tracks with a middle point. They go into the
[Gerber files](./gerber-drill) as true arcs, into the [KiCad export](./export-kicad)
as KiCad arcs, into the [3D view](./view-3d) and STEP export, the
[Specctra export](./autorouter) and the [length report](./lengths) with
their true length. The [DRC](./drc) checks them with their curved shape.

## For scripts and AI agents

- [`pcb.route`](../reference/engine-api#pcb-routestart-pcb-route-pcb-addtracks) with `arcRadius` returns
  the rounded preview (`drawn`).
- [`pcb.addTracks`](../reference/engine-api#pcb-routestart-pcb-route-pcb-addtracks) with `arcRadius`
  puts a route in with rounded corners.
- [`pcb.roundCorners`](../reference/engine-api#pcb-roundcorners) rounds (or,
  with `sharpen`, straightens) the corners of routed tracks.
