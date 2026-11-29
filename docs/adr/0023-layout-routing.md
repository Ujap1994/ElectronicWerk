# ADR-0023: Layout routing

- **Status:** accepted
- **Date:** 2026-11-29
- **Milestone:** M22

## Context

M22 brings the routing aids of professional layout tools: arc tracks while
routing and rounded corners of routed tracks, the fan-out of BGA and QFN
parts, bus routing (several tracks at once) and a built-in autorouter next
to the external one through Specctra (M14). All of them must keep the
design rules exactly, keep the 45° rule of the project (right angles only
when the user allows them) and stay responsive on large boards.

## Decision

### Arcs are computed by the engine, also for the preview

An arc replaces a corner and is tangent to both segments; its radius is
limited by the segments (half a segment shared with the next corner, the
whole first and last one) and by the rules: an arc that comes too close to
other copper gets half, then a quarter of the radius, or the corner stays.
The engine computes the rounded path for the live preview too (`drawn` in
`pcb.route`), including the corner between the fixed part of the route and
the live path, so the preview is exactly what goes into the board. The
editor keeps the rounded paths of layers the route has left. Rounding routed
tracks joins them into chains only where nothing else meets at a joint (a
pad, via or third track keeps its corner), so connections never move.
Arcs are stored as tracks with a middle point, which every output already
handled.

### Fan-out recognises the package from the pad arrangement

No package attribute is needed: pads on a grid of at least 3 × 3 that fill
half of it are a ball grid, everything else is treated as rows along the
edges. Dog-bones point diagonally out of every quarter of a grid (the
usual escape pattern that keeps the channels free), rows lead outwards along
the pad's long axis and stagger their vias in up to three rows. A via in a
pad is always marked filled and capped (IPC-4761 type VII), so the DRC's
via-in-pad check agrees. Every new via and track is checked against the
board, the other new copper and the hole-to-hole distance before it is
placed.

### A bus is a pair with more lanes

Bus routing generalises the differential pair router (M15): the centre line
is routed as one wide track whose width is all tracks plus their gaps, with
the copper of every net of the bus as its own (the router's `Request` got a
`bus` list of such nets), and each track is the centre line moved to its
lane with mitred bends. Lanes follow the order of the starts across the bus,
so tracks never cross. Two details made it work on real parts: the tracks
first run straight out of a row of pads (the shortest of a few lengths that
clears the neighbouring pads), and the straight end piece is longer by the
widest lane, because outer lanes lose that much at the next mitre. A bus
that would bend more than the corner mode allows is shortened, never drawn.

### The autorouter: grids for the search, shapes for the result

A shape-based router (like Freerouting) was too large a step for one
milestone; a pure grid router breaks rules wherever the grid is coarser than
the copper. The built-in autorouter combines both:

- **Occupancy grids** per net class and copper layer (pitch: half of the
  smallest track width plus clearance, at least 50 µm, at most four million
  cells per layer) say where a track or a via of a net may be, computed once
  from the real shapes and rules (class against class), with a second set
  for the copper of the current run that rip-up can clear.
- **Exact steps near copper.** Cells within the clearance plus 0.71 of a cell
  of any copper are marked _near_; every search step from or into such a
  cell is checked against the real shapes (cached). Without this, a third of
  the paths found on a dense board failed the final check by a fraction of a
  cell.
- **A\*** in eight directions and through vias, with costs for length,
  bends, vias and a preferred direction per layer (alternating), within a
  window around the connection; vias never land in pads without a hole, and
  the holes of new vias keep other vias at the hole-to-hole distance.
- **Geometry** is made from the cells: the cells at both ends that are not
  free (inside the pads) are left to the joins, which try the first two dozen
  cells for a two-segment 45° way to the exact pad centre; the rest is
  straightened into long octilinear segments, each checked against every
  rule (also custom rules) and the copper placed so far.
- **Rip-up and reroute.** A connection without a way searches again with the
  run's copper passable at a cost; the connections whose copper lies on that
  path (found in an R-tree of the placed copper) are taken out and routed
  after it. The best pass is kept, and two passes without improvement end
  the run.
- **Net classes are sized from the net** (`Router::start_with`), not from the
  copper at a connection's start, which may belong to a neighbour.

On a dense four-layer board with 1,268 connections, routing from scratch
reaches 96 % in the first pass (14 s) and 97 % after rip-up (about 40 s,
release build); the design rules check finds no clearance problem once the
zones are filled again. Zone fills are no obstacle (as in interactive
routing), and applying a result refills the zones in the same step.

### Runs in the background, applied as one step

The engine dispatches one request at a time, so a long run cannot block it:
`pcb.autoroute` copies the board and its rules into a thread and returns a
job; `pcb.autorouteStatus` reports progress from a shared counter, a flag
stops the run (what is routed stays available), and `pcb.autorouteApply`
commits the result as one undo step only if the board is still the one the
run started from. Scripts and the command line use `wait`, and
`design.route` (MCP `route_board`, `ewerk board route`) now uses the same
autorouter instead of the single-layer walkaround of M12.

## Consequences

- Every routing aid keeps the design rules; the DRC after fan-out, bus
  routing, rounding and autorouting finds nothing new.
- The autorouter is good for boards up to a few thousand connections; very
  large boards take minutes and some connections remain for hand routing.
  The external router stays available for those cases.
- Differential pairs keep mitred corners; concentric arcs for pairs and
  routing whole buses through vias are left for later.
- A synthetic _Routing demo_ (`ewerk synth routing`) provides a board with a
  BGA and a QFN for documentation, tests and trying the tools.
