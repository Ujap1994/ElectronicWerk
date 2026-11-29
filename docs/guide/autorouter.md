# Autorouter

The **Autorouter** in the board toolbar (or **Board: autorouter** in the
[command palette](./command-palette)) routes the unrouted connections of a
board automatically. It has two tabs:

- **Built-in** — ElectronicWerk's own autorouter, right in the app.
- **External (Specctra)** — hand the board to an external autorouter such
  as Freerouting and read its result back.

![The routing demo board before routing](/screenshots/routing-demo-board.png)

## The built-in autorouter

![The built-in autorouter](/screenshots/autorouter-builtin.png)

1. Place every part and draw the board outline. Route the critical nets by
   hand first ([differential pairs](./routing#differential-pairs), fast
   clocks, [buses](./bus-routing)) and [lock](./layout-editor) the tracks you
   want to keep (**L**).
2. Open **Autorouter** → **Built-in** and choose what to route:

   | Option                       | Meaning                                                                                                                     |
   | ---------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
   | **Connections**              | _Every unrouted connection_, or _Only the nets of the selection_ (select a track, pad or via of each net first).            |
   | **Layers**                   | The copper layers it may use. Leave out an inner layer that is a plane.                                                     |
   | **Vias between the layers**  | Through vias where a connection changes layers. Off: every connection stays on one layer.                                   |
   | **Route from scratch**       | Takes out the unlocked tracks and vias of these nets first (free vias, such as stitching vias, stay) and routes them again. |
   | **Rip-up passes** (advanced) | How many times connections that found no way may take others out of their way (default 6).                                  |

3. Click **Start routing**. A progress bar shows how many connections are
   routed and which pass runs; the app stays usable. **Stop** ends the run
   early — what is routed so far can still be applied.
4. When it is done, the dialog says how many connections it routed, with
   how many vias, and names the nets that found no way. **Apply** puts the
   result into the board as one undo step (the zones are filled again around
   the new copper); **Discard** forgets it.

![The result: 52 of 53 connections routed](/screenshots/autorouter-done.png)

![The routed demo board](/screenshots/autorouter-board.png)

If the board changed while the autorouter ran (you moved a part, for
example), the result is not applied: run it again.

### What it does

The built-in autorouter routes one connection after another, the short ones
first:

- **Search.** For each net class and copper layer it lays a grid over the
  board (half a track width plus clearance per cell, at least 0.05 mm). A
  cell is free for a net when a track of the class there keeps the
  clearance to every other net's copper, to holes, keep-out areas and the
  board edge; a second grid says the same for a via. An A\* search finds
  the cheapest way through these grids in eight directions and through
  vias — straight runs are cheap, bends and vias cost extra, and every layer
  prefers one direction (alternately horizontal and vertical), so the
  routing comes out tidy.
- **Rules.** Near copper, every step of the search is checked against the
  real shapes; the finished route — octilinear segments joined to the pads
  at 45° — is checked once more against every rule of the
  [design rules](./design-rules), also custom rules, and against the tracks
  and vias of this run. Vias never land in an SMD pad, and keep the
  hole-to-hole distance.
- **Rip-up and reroute.** A connection that finds no way searches again,
  this time allowed to cross the copper of other routed connections at a
  cost; the connections it would cross are taken out and routed again after
  it, in the next pass. The best pass is kept; the run stops when two
  passes in a row bring nothing better.
- **What stays.** Locked tracks and the routing already on the board stay
  (unless _Route from scratch_). Zone fills are no obstacle — as with
  interactive routing, the zones are filled again around the new copper.

Bends are 45° (right angles only when you
[allow them](./routing#corners)). Vias go through the board and
take the sizes of their net's class.

A small board with a few dozen connections routes in a few seconds; a dense
four-layer board with 1,300 connections in under a minute. Connections that
find no way are reported; route them by hand, move parts apart, allow more
layers or rip up a congested area and run again.

### Tips

- Leave planes (an inner ground layer) out of the layers, and route power
  with wide tracks by hand or give power nets their own
  [net class](./design-rules) with wider tracks — the autorouter uses the
  class widths.
- [Fan out](./fanout) BGAs first: the dog-bones give the autorouter clean
  starting points.
- Run the [design rules check](./drc) afterwards; it finds nothing the
  autorouter made, but it checks the whole board.

### From the command line and scripts

`ewerk board route <project>` uses the built-in autorouter:

```sh
ewerk board route MyProject --ripup            # route every net from scratch
ewerk board route MyProject --net SDA --net SCL
ewerk board route MyProject --layer cu.top --layer cu.bottom --no-vias
```

The [MCP tool](./automation) `route_board` does the same for AI agents.
[`pcb.autoroute`](../reference/engine-api#pcb-autoroute) runs it from
scripts — in the background with
[`pcb.autorouteStatus`](../reference/engine-api#pcb-autoroute) and
[`pcb.autorouteApply`](../reference/engine-api#pcb-autoroute), or with
`wait` in one call.

## External autorouters (Specctra)

ElectronicWerk writes the board as a **Specctra DSN** file for an external
router such as **Freerouting**; the router routes it and saves a **Specctra
session (SES)**, and ElectronicWerk reads the routing back.

![The external autorouter tab](/screenshots/autorouter-dialog.png)

### Routing a board

1. Open the board in the [layout editor](./layout-editor). Place every part
   and draw the board outline first; [lock](./layout-editor) tracks you want
   to keep (<kbd>L</kbd>).
2. Choose **Autorouter** in the toolbar and the **External (Specctra)** tab.
3. **Export DSN file…** saves the board as `<board>.dsn` (next to the
   project by default).
4. Open the DSN file in the router (in Freerouting: _File → Open_), let it
   route and save the result as a session file (_File → Export Specctra
   Session File_).
5. Back in ElectronicWerk, **Import session file…** and choose the `.ses`
   file.

The result line says how many tracks and vias came in and how many were
replaced. Nets of the session that the board does not have, and layers it
does not have, are named and skipped.

After the import, [fill the zones](./zones) and run the
[design rules check](./drc): routers keep to the rules of the DSN file, but
zones and your own [custom rules](./design-rules) are checked only by
ElectronicWerk.

### What the router gets

| In the DSN file        | From                                                                                                          |
| ---------------------- | ------------------------------------------------------------------------------------------------------------- |
| Copper layers          | The stack-up (`F.Cu`, `In1.Cu`, …, `B.Cu`).                                                                   |
| Boundary and keep-outs | The board outline; cut-outs and [keep-out areas](./zones#keep-out-areas) (tracks, vias).                      |
| Planes                 | Copper pours with a net (the router treats them as connected areas).                                          |
| Parts and pads         | Every footprint as placed, its pads with their shape on each copper layer; holes without copper as keep-outs. |
| Nets and classes       | Every net with its pins; one class per [net class](./design-rules) with its track width, clearance and via.   |
| Vias                   | The through via of every class; when the rules allow them, [blind, buried and microvias](./vias) too.         |
| Existing routing       | Tracks and vias: the router may change them; **locked** ones are marked _protect_, so the router keeps them.  |

Coordinates are micrometres with the y axis up, like the board.
