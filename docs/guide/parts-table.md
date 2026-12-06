# Parts table

The **parts table** shows every part of the schematic in one table — its
value, footprint, manufacturer, part number, the other fields and the flags —
and lets you edit many parts at once. Open it with the table button in the
schematic toolbar or **Schematic: parts table** in the
[command palette](./command-palette).

![The parts table with equal parts grouped](/screenshots/parts-table.png)

## Rows and columns

| Column                    | What it holds                                                                                                                                      |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Parts**                 | The designators of the row (`R1–R3, R7`)                                                                                                           |
| **Qty**                   | How many parts the row stands for                                                                                                                  |
| **Value**                 | The value shown on the sheet                                                                                                                       |
| **Footprint**             | The footprint; a name of the project library, a [footprint wizard](./footprint-wizard) preset (`0603`) or of the base library. Empty takes it away |
| **Manufacturer**, **MPN** | The order data, as the [bill of materials](./bom-placement) shows it                                                                               |
| Further fields            | Every field a part of the schematic has (`Tolerance`, `LCSC`, …), one column each                                                                  |
| **DNP**                   | Do not place: the part stays in the design but is not assembled                                                                                    |
| **Not in BOM**            | The part is left out of the bill of materials                                                                                                      |
| **Sheet**                 | The sheets the parts are on                                                                                                                        |

Power symbols and flags are no parts and do not show.

## Editing

Click a cell and type. Changed cells turn blue, and the line at the bottom
counts the changed parts. Nothing changes in the project until you click
**Apply**: then every change goes in at once, as **one undo step** (_Edit
parts_). **Cancel** forgets them.

- **Group equal parts** (on by default) puts parts with the same symbol,
  value, footprint, fields and flags into one row. An edit in a grouped row
  changes every part of it — set the part number of all 10 kΩ resistors in
  one go. A cell whose parts differ shows _different values_; typing there
  gives them all the new text.
- **Filter** shows the rows with every word you type in the designator,
  value, footprint or any field.
- **Add column** adds a field (`Voltage`, `LCSC`) that parts do not have
  yet; fill it in and apply.

Units of one part (the gates of an op amp) are one row: an edit changes every
unit.

## Prices and stock

With a Mouser or DigiKey key in the [settings](./settings#prices-and-stock),
**Prices** asks both distributors about every part number (**MPN**) of the
table and adds four columns:

| Column         | What it shows                                                                           |
| -------------- | --------------------------------------------------------------------------------------- |
| **Stock**      | What the distributor of the best offer has in stock — red when it is less than you need |
| **Each**       | The unit price at the quantity you need (its price break)                               |
| **Total**      | The price of the row's parts for all boards                                             |
| **Best offer** | The distributor and its order number; a click opens the product page in your browser    |

The quantity is the number of parts in the row times **Boards**. The best
offer is the cheapest one that has enough in stock (or the cheapest at all
when none has). The line at the bottom adds up the parts for all boards and
counts the parts without a price — no MPN, or not found. The answers are kept
while the app runs, so changing **Boards** asks nobody again.

![Prices and stock of the parts for ten boards](/screenshots/parts-table-prices.png) The same changes can be scripted with
[`design.setMany`](../reference/engine-api#design-set).
