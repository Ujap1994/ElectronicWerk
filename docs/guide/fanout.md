# Fan-out of BGA and QFN parts

Before the pads of a dense part can be routed, they need a way out:
**fan-out** puts a short track and a via at every pad, so each pad reaches
the inner and bottom layers. For a ball grid array (BGA) this is the first
step of every layout; for QFN, QFP and SOIC parts it brings the pins to the
layers where the rest of the routing runs.

![The fan-out dialog for a BGA and a QFN](/screenshots/fanout-dialog.png)

## Fanning out parts

1. **Select the parts** in the layout editor (click a footprint, Shift+click
   for more; clicking one of its pads counts too).
2. Click **Fan-out** in the board toolbar (or **Board: fan out the pads of
   BGA and QFN parts** in the [command palette](./command-palette)).
3. Check the options and the summary, then click **Fan out**.

The tracks and vias go into the board as one undo step and are selected.
Without a selection the dialog asks you to select the parts first.

## How the pads are recognised

ElectronicWerk looks at how the pads of each part are arranged:

| Pads                                                                               | What they get                                                                                                                                                                                                                                                             |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Grid (BGA)** — at least three rows and columns, at least half of the grid filled | A **dog-bone** per ball: the via sits in the middle of the four balls next to it, diagonally away from the centre of the part — every quarter of the array points outwards, so the channels between the vias stay free for routing.                                       |
| **Rows (QFN, QFP, SOIC)** — pads along the edges                                   | A short track **outwards** along the pad's long side (a square pad: towards the nearest edge) and a via beyond the pad end. Where the pads are too close for vias side by side, every other via moves out by one via — the vias stand **staggered** in two or three rows. |

![Dog-bones of a 6 × 6 BGA: the vias point out of every quarter](/screenshots/fanout-bga.png)

![A QFN: tracks outwards, staggered vias, thermal vias in the exposed pad](/screenshots/fanout-qfn.png)

## Options

| Option                                | Meaning                                                                                                                                                            |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Vias**                              | _Dog-bone, in the pad where nothing else fits_ (default), _Dog-bone only_ or _Via in pad only_.                                                                    |
| **Via type**                          | Through vias, or [microvias](./vias) to the next layer when the design rules allow them.                                                                           |
| **Thermal vias in an exposed pad**    | A large pad in the middle (the exposed pad of a QFN) gets a grid of vias of its net at a 1 mm pitch (or more for large vias), for heat and a low-impedance ground. |
| **Own sizes** (advanced working mode) | Via diameter, drill and track width for this fan-out. Otherwise the sizes come from the [design rules](./design-rules) of each pad's net class.                    |

**Via in pad** puts the via into the pad itself. It is marked **filled and
capped** ([IPC-4761 type VII](./padstacks-and-via-filling)), so solder cannot
run into the hole — tell your board maker, as this costs extra. _Auto_ uses
the pad only where no dog-bone fits, for example between the balls of a
0.5 mm BGA.

## What is left out

The summary lists what every part gets (dog-bones, vias in pads, thermal
vias) and which pads are left out, and why:

- **already connected** — a track or via of the pad's net touches it (run
  the fan-out again after routing some pads: only the rest get vias);
- **without room for a via** — no via keeps the rules (choose smaller vias,
  microvias or via in pad);
- **without a net**, or **the only pad of their net** — nothing to connect;
- **through-hole** — the pad reaches every layer already.

Every via and track keeps the clearances to the board, to the other new
copper, the hole-to-hole distance, keep-out areas and the board edge. The
[DRC](./drc) finds nothing to complain about afterwards.

## For scripts and AI agents

[`pcb.fanout`](../reference/engine-api#pcb-fanout) previews (without
`apply`) or applies a fan-out of the given footprints.
