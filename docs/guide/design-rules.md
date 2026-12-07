# Design rules

The design rules say how close copper may come to other copper, how wide
tracks must be, how large vias and holes are, and how far copper stays from
the board edge. The router, the zone filler and the
[design rules check](./drc) all use the same rules. They live in the
project's **Design rules** document, so they travel with the project and
every board of it uses them.

Open them with the **Design rules** button in the board toolbar or
**Board: design rules and net classes** in the command palette. The dialog
has six tabs; **Save the rules** stores all of them as one undo step
(`design-rules`).

There are three levels, from general to specific:

1. **Board minimums** — what the board maker can manufacture. Nothing goes
   below them.
2. **Net classes** — sizes for groups of nets (signals, power, …).
3. **Custom rules** — conditions in a small query language for everything
   else (high-voltage spacing, an RF area, thin tracks under a fine-pitch
   part).

## Net classes

![Net classes with their sizes](/screenshots/layout-rules-classes.png)

Every net belongs to exactly one net class. A class sets:

| Field                    | Used for                                                                                                                               |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------- |
| Clearance                | Copper-to-copper distance to other nets. Between two classes, the larger clearance applies.                                            |
| Track width              | The width of new tracks of the class.                                                                                                  |
| Via diameter, via drill  | The size of new vias of the class.                                                                                                     |
| Microvia diameter, drill | The size of new [microvias](./vias) of the class.                                                                                      |
| Diff. pair width and gap | The sizes of a [differential pair](./routing#differential-pairs) of the class (from its impedance profile when it has one, see below). |
| Current                  | The highest current a net of the class carries (amperes, empty: not checked). See [Current capacity](#current-capacity).               |

The first class, `Default`, holds every net that no other class claims; it
cannot be renamed or removed. **Add a net class** copies the `Default`
values into a new class. The **Nets** column counts the nets of each class
on the board (hover over it to see their names).

### Assigning nets

**Assign nets by name** lists patterns: a net whose name matches a pattern
belongs to its class, and the first matching pattern wins. `*` stands for
any text and `?` for one character:

| Pattern  | Matches                 |
| -------- | ----------------------- |
| `GND`    | `GND` only              |
| `+*V*`   | `+5V`, `+3V3`, `+12V`   |
| `USB_D?` | `USB_DP`, `USB_DN`      |
| `*`      | every net (put it last) |

A net class set directly on a board net (by an import, for example) wins
over the patterns.

## Board minimums

![The board minimums](/screenshots/layout-rules-minimums.png)

| Minimum                    | Default | Checked by the DRC as                                   |
| -------------------------- | ------- | ------------------------------------------------------- |
| Clearance                  | 0.2 mm  | `clearance`                                             |
| Track width                | 0.2 mm  | `track-width`                                           |
| Via diameter               | 0.5 mm  | `via-diameter`                                          |
| Via drill                  | 0.3 mm  | `via-drill`                                             |
| Annular ring               | 0.13 mm | `annular-ring`                                          |
| Hole                       | 0.3 mm  | `hole-size`                                             |
| Hole to hole               | 0.25 mm | `hole-to-hole`                                          |
| Copper to edge             | 0.3 mm  | `copper-to-edge`                                        |
| Silkscreen width           | 0.12 mm | `silk-width`                                            |
| Silkscreen text height     | 0.8 mm  | `silk-text`                                             |
| Solder mask web            | 0.1 mm  | `mask-web`                                              |
| Microvia diameter          | 0.2 mm  | `via-diameter`                                          |
| Microvia drill             | 0.1 mm  | `via-drill`                                             |
| Clearance to the enclosure | 0.5 mm  | `mechanical-clearance` ([enclosure check](./enclosure)) |

**Max. aspect ratio of plated holes** (default 10 : 1) is the board
thickness divided by the drill of a plated hole; smaller holes in a thicker
board cannot be plated reliably (`drill-aspect`).

### Board makers

![A board maker's values](/screenshots/layout-rules-maker.png){width=480}

**Board maker** fills the minimums with what the standard service of a
board maker manufactures: choose the maker and click **Use its values**.
The values come from the makers' published capabilities (December 2026);
the button with the maker's name opens that page. Board makers change
their capabilities and charge extra for finer values, so check the page
before you order. The switches for blind, buried and microvias stay as
they are.

| Maker        | Service                        | Track / clearance | Via drill / diameter | Annular ring | Mask web | Aspect ratio |
| ------------ | ------------------------------ | ----------------- | -------------------- | ------------ | -------- | ------------ |
| JLCPCB       | 1–2 layers, 1 oz               | 0.127 mm          | 0.3 / 0.56 mm        | 0.13 mm      | 0.1 mm   | 10 : 1       |
| PCBWay       | Standard PCB                   | 0.1 mm            | 0.2 / 0.5 mm         | 0.15 mm      | 0.1 mm   | 10 : 1       |
| AISLER       | 2 layers, 1.6 mm               | 0.15 mm           | 0.3 / 0.7 mm         | 0.2 mm       | 0.1 mm   | 8 : 1        |
| Eurocircuits | Pattern class 6, drill class C | 0.15 mm           | 0.35 / 0.6 mm        | 0.125 mm     | 0.1 mm   | 8 : 1        |
| OSH Park     | 2 layers                       | 0.152 mm          | 0.254 / 0.508 mm     | 0.127 mm     | 0.1 mm   | 10 : 1       |

The [manufacturability checks](./drc#manufacturability) of the design rules
check then compare the board with these values.

Below the minimums, two switches allow vias that do not go through the
whole board (both off by default, because not every board maker offers
them):

- **Allow blind and buried vias** — vias from an outer to an inner layer
  (blind) or between inner layers (buried);
- **Allow microvias** — laser-drilled vias between neighbouring layers,
  measured against the microvia minimums.

Vias of a type that is not allowed are reported by the DRC as `via-type`.
See [Blind, buried and microvias](./vias).

### Current capacity

![The Current column of the net classes](/screenshots/current-capacity-classes.png)

A track carrying current gets warm. Give a net class (column **Current**)
or a custom rule (constraint **Current**) the highest current its nets
carry, and the DRC checks every track of them: it computes the temperature
rise of the track from its width, the copper thickness of its layer in the
[stack-up](./board-setup#stack-up) and the current, after the fit of IPC-2152 (figure
5-2, without modifiers — conservative for inner layers too). A track that
gets warmer than **Max. temperature rise of tracks** (default 10 K) is
reported as `track-current`, with its temperature rise and the width that
would keep it within the limit:

![Tracks of the power class too narrow for 2 A](/screenshots/current-capacity-findings.png)

```text
Track width 0.25 mm carries 2 A with a temperature rise of 72 K;
0.62 mm keeps it within 10 K (net class Supply, IPC-2152)
```

A minimum width only says what the board maker can make; the current
check says what the track needs. Short branches of a supply net to a
capacitor or a protection diode carry far less than the main path: a custom
rule with a smaller current for them (for example `A.width < 0.3mm` or
`A.intersectsCourtyard('C12')`) keeps the check meaningful. The
[track width calculator](./calculators) gives the same numbers for single
values.

The defaults suit common low-cost prototype services. A
[board preset](./board-setup#presets) sets them for other kinds of boards.
Net classes and custom rules never go below these values (except a custom
copper-to-edge distance, which may be smaller for edge connectors).

## Impedance

The **Impedance** tab gives net classes a controlled impedance: in the
beginner working mode you pick the interface of a class (USB 2.0, Ethernet,
50 Ω RF, …) and the widths and gaps are computed from the stack-up; in the
advanced mode you edit impedance profiles and their sizes per layer. The
router uses the sizes of the layer it routes on, and the DRC warns about
tracks that miss the target. See [Controlled impedance](./impedance).

![The impedance tab in the beginner mode](/screenshots/impedance-beginner.png)

## Lengths

The **Lengths** tab sets the largest **skew** (length difference) of the
differential pairs of every net class and the **length groups**: nets whose
lengths must match within a tolerance. See [Length matching](./lengths).

## Custom rules

![Two custom rules, one with a syntax error](/screenshots/layout-rules-custom.png)

A custom rule has a **name**, a **condition** and the **constraints** it
sets. Every constraint is optional: tick the ones the rule sets and enter
their values. Rules apply in order, and **later rules win** over earlier
ones for the same constraint. Switch a rule off with **On** to try a design
without it.

| Constraint               | Applies to                                                                                       |
| ------------------------ | ------------------------------------------------------------------------------------------------ |
| Clearance                | Pairs of copper items of different nets                                                          |
| Min. / max. track width  | Tracks                                                                                           |
| Track width for routing  | New tracks drawn with the router                                                                 |
| Min. via diameter, drill | Vias                                                                                             |
| Min. annular ring        | Vias and plated pads                                                                             |
| Min. hole                | Pad holes                                                                                        |
| Min. hole to hole        | Pairs of holes                                                                                   |
| Copper to edge           | Copper items near the board edge                                                                 |
| Min. creepage            | Pairs of copper items on the outer layers: the path along the surface ([creepage](./creepage))   |
| Current                  | Tracks: the highest current, checked against their width ([current capacity](#current-capacity)) |

The condition is checked as you type: a mistake shows the position and what
is wrong, and the rule is skipped until it is fixed (the DRC also reports it
as `rule-error`).

### The condition language

A condition looks at the properties of **A**, the item being checked, and
for rules between two items (clearance, hole to hole) also of **B**, the
other item. A pairwise rule matches in both directions, so
`A.netclass == 'HV' && B.netclass != 'HV'` covers both orders.

| Property     | Value                                                                    |
| ------------ | ------------------------------------------------------------------------ |
| `type`       | `'pad'`, `'track'`, `'via'` or `'zone'`                                  |
| `net`        | Net name (`''` without a net)                                            |
| `netclass`   | Net class name                                                           |
| `layer`      | The copper layer being checked: `'cu.top'`, `'cu.in1'`, `'cu.bottom'`, … |
| `designator` | Designator of the footprint (pads)                                       |
| `footprint`  | Footprint name (pads)                                                    |
| `pad`        | Pad number                                                               |
| `side`       | `'top'` or `'bottom'` (pads)                                             |
| `width`      | Track width in mm                                                        |
| `diameter`   | Via diameter or pad size in mm                                           |
| `drill`      | Drill in mm                                                              |
| `viaType`    | `'through'`, `'blind'`, `'buried'` or `'micro'` (vias)                   |

| Syntax                             | Meaning                                                      |
| ---------------------------------- | ------------------------------------------------------------ |
| `==`, `!=`                         | Equal, not equal. Text compares with `*` and `?` wildcards.  |
| `<`, `<=`, `>`, `>=`               | Comparisons of numbers                                       |
| `&&`, `\|\|`, `!`, `( )`           | And, or, not, grouping                                       |
| `'text'` or `"text"`               | Text values                                                  |
| `0.2mm`, `8mil`, `200um`, `0.01in` | Numbers with units (mm without a unit)                       |
| `A.insideZone('RF')`               | True for items inside the zone (or keep-out area) named `RF` |
| `A.inRoom('Power')`                | True for items inside the [room](./rooms) named `Power`      |
| `A.intersectsCourtyard('U1')`      | True for items that touch the courtyard of the part `U1`     |
| `true`, `false`                    | Constants; an empty condition matches everything             |

Examples:

| Condition                                  | Use                                             |
| ------------------------------------------ | ----------------------------------------------- |
| `A.netclass == 'HV' && B.netclass != 'HV'` | Wider spacing between mains and low voltage     |
| `A.net == 'USB_D?'`                        | Fixed track width for the USB pair              |
| `A.type == 'via' && A.layer == 'cu.top'`   | Via sizes (vias are checked on their top layer) |
| `A.designator == 'U3' && A.type == 'pad'`  | Smaller clearance at a fine-pitch part          |
| `A.insideZone('Antenna')`                  | Different rules in a named area                 |
| `A.inRoom('Mains') && !B.inRoom('Mains')`  | [Creepage](./creepage) out of a room            |
| `A.width < 0.3mm`                          | Narrow tracks only                              |
| `A.viaType == 'micro'`                     | Microvias only                                  |

## Checks

![Severities of the checks](/screenshots/layout-rules-checks.png)

The **Checks** tab sets how serious each [DRC check](./drc#what-is-checked)
is: **Error**, **Warning** or **Ignore**. Only changes from the defaults are
stored.
