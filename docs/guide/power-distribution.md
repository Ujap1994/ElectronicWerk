# Power distribution

Copper has a resistance. A supply net carries the current of every part
from the regulator or connector to the pins, and on the way the voltage
drops: a little on short, wide tracks, a lot on long, thin ones. A part at
the end of a thin track may get noticeably less than its supply voltage,
and a track or via that carries too much current gets hot.

The **power distribution analysis** computes this **DC voltage drop**
("IR drop") of a supply net: the voltage at every part, the current in
every track and via and the copper that carries more than it should.

![The power distribution of +5V: the driver U2 sees the largest drop, its 0.5 mm branch is too thin for 1.5 A](/screenshots/power-dialog.png)

## Running the analysis

Open the board and choose **Tools → Power distribution** (or
**Board: power distribution** in the command palette).

1. **Net**: the supply net. Nets with a voltage in their name (`+3V3`,
   `+5V`, `1V8`, `VCC`, `GND` …) come first.
2. **Source pad**: the pad the current comes from — the output pin of a
   regulator, or the pin of a power connector. A connector of the net is
   suggested, then a regulator.
3. **Voltage at the source**: taken from the net name when it says one
   (`+3V3` → 3.3 V, `+12V` → 12 V); type it otherwise.
4. **Loads**: every other pad of the net, with the **current** it draws in
   milliamperes. Pads that draw nothing (decoupling capacitors, pins that
   only pass the supply on) keep 0. With more than a dozen pads a filter
   finds them by designator or value.
5. **Analyse**.

The setting is kept with the board (one step to undo), so the analysis can
run again after changes to the layout — open the dialog and press
**Analyse**. Every net has its own setting.

The demo board used for the pictures is made with `ewerk synth power`: a
connector feeds three ICs over `+5V` tracks of different widths, and a
ground pour covers the bottom side.

![The demo board: J1 feeds U1, U2 and U3 over a 1 mm trunk and branches of 0.6, 0.5 and 0.3 mm](/screenshots/power-board.png)

## Results

- **The summary**: the largest drop, in millivolts and in percent of the
  source voltage, the pad where it is, the total current and the power lost
  in the copper.
- **The loads**: the current, the voltage and the drop at every load pad. A
  pad that no copper of the net joins to the source shows `–` and a
  warning.
- **Warnings**: tracks, vias and through-hole pads that carry more current
  than IPC-2152 allows for the temperature rise (10 K by default), and zone
  copper whose current per millimetre of width is more than a 1 mm track
  of that copper may carry. Equal findings on several tracks or vias are
  shown once with how many there are. **Show** closes the dialog, moves the view
  to the track or via and selects it, so you can widen it at once (the
  [track width](./routing) in the properties, or **Widen tracks** in the
  Tools menu).
- **The picture** of every layer with copper of the net: tracks, pads, vias
  and zones coloured from green (the smallest drop on the layer) to red
  (the largest). The scale below shows the two values; each layer has its
  own scale, so the spread of the current shows on a plane as well as on
  thin tracks.

![The ground pour on the bottom side: the current of U2 spreads from its via to the connector](/screenshots/power-ground.png)

### Ground nets

On a ground net (a source voltage of 0 V) the current flows back from the
parts to the source, so the ground pins of the parts lie **above** the
source. The dialog shows this as a **rise** in millivolts. The same holds
for negative supplies: a pin of a −12 V net with a drop of 20 mV is at
−11.98 V.

![Show: the overloaded track selected on the board](/screenshots/power-show.png)

## How it is computed

The copper of the net becomes a network of resistors, solved for the
voltage at every point:

| Copper                    | Model                                                                                                                                     |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| **Track** (straight, arc) | One resistor, `ρ · length / (width · thickness)`. A track that ends on the middle of another track splits it there.                       |
| **Pad**                   | One node per copper layer (the pad is much wider than its length).                                                                        |
| **Via, through-hole pad** | One node per layer it reaches, joined by the plated barrel: `ρ · height / (π · (drill − plating) · plating)` between neighbouring layers. |
| **Zone** (pour, plane)    | Square cells; neighbouring cells are joined by the sheet resistance `ρ / thickness`. Cells under pads, vias and track ends join those.    |

- **Copper thickness** per layer comes from the [stack-up](./board-setup)
  (35 µm for 1 oz).
- **Resistivity** of copper is 1.724 × 10⁻⁸ Ω·m at 20 °C and rises by
  0.393 % per kelvin; the analysis uses a copper temperature of 25 °C.
- **Plating** of via and hole walls is 25 µm.
- **Cells** of zones are chosen from the size of the pours (from 0.1 mm on
  small boards to at most 1 mm), about 60 000 cells in all.

**Copper and limits** in the dialog changes the copper temperature, the
plating and the allowed temperature rise of the current limits.

The source pad keeps its voltage and every load draws its current; the
voltages follow from Kirchhoff's current law, solved with conjugate
gradients. A board of a few hundred square centimetres takes well under a
second.

::: tip Accuracy
Track and via resistances are exact for the given copper; the drop across a
zone is accurate to a few percent (the cells), and better with finer cells.
Real boards add the resistance of solder joints, plating variation and the
heating of the copper itself — keep a margin.
:::

## In scripts and AI agents

The engine methods [`pcb.powerPads` and
`pcb.powerAnalysis`](../reference/engine-api#pcb-powerpads-pcb-poweranalysis)
run the analysis without the dialog — from a [script](./automation), the
command line (`ewerk call pcb.powerAnalysis '{"doc": …, "net": "+5V"}'`) or
an AI agent through the MCP server. Without `source`, `voltage` and `loads`
they use the setting saved with the board.
