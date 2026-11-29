#!/usr/bin/env python3
"""Generates the synthetic KiCad test project `crates/ew-kicad/tests/fixtures/units`.

One part of two units on two sheets (J1), a diode with the pin name K twice,
a pin with a no-connect flag and a lone pin with a wire stub, and a board
with the nets KiCad gives the pads. `units.net` is KiCad's own netlist of
the schematic (`kicad-cli sch export netlist`); KiCad finds no parity
problem between schematic and board. Everything is made up for tests.
Run from the repository root: `python3 scripts/make-kicad-units-fixture.py`,
then `kicad-cli sch export netlist --format kicadsexpr -o units.net
units.kicad_sch` in the fixture folder (replace the absolute `source` path
in its header with `units.kicad_sch`; delete `units.kicad_prl`).
"""

import os

out = "crates/ew-kicad/tests/fixtures/units"
os.makedirs(out, exist_ok=True)
ROOT = "10000000-0000-4000-8000-000000000000"
SA, SB = "10000000-0000-4000-8000-0000000000a0", "10000000-0000-4000-8000-0000000000b0"
LIB = '''(lib_symbols
    (symbol "T:Dual" (pin_names (offset 1.016)) (exclude_from_sim no) (in_bom yes) (on_board yes)
      (property "Reference" "J" (at 0 3.81 0) (effects (font (size 1.27 1.27))))
      (property "Value" "Dual" (at 0 -3.81 0) (effects (font (size 1.27 1.27))))
      (property "Footprint" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
      (property "Datasheet" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
      (property "Description" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
      (symbol "Dual_1_1"
        (rectangle (start -2.54 1.27) (end 2.54 -1.27) (stroke (width 0) (type default)) (fill (type none)))
        (pin passive line (at -5.08 0 0) (length 2.54) (name "u" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
        (pin passive line (at 5.08 0 180) (length 2.54) (name "o" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27))))))
      (symbol "Dual_2_1"
        (rectangle (start -2.54 1.27) (end 2.54 -1.27) (stroke (width 0) (type default)) (fill (type none)))
        (pin passive line (at -5.08 0 0) (length 2.54) (name "u" (effects (font (size 1.27 1.27)))) (number "3" (effects (font (size 1.27 1.27)))))
        (pin passive line (at 5.08 0 180) (length 2.54) (name "o" (effects (font (size 1.27 1.27)))) (number "4" (effects (font (size 1.27 1.27)))))))
    (symbol "T:D" (pin_names (offset 1.016)) (exclude_from_sim no) (in_bom yes) (on_board yes)
      (property "Reference" "D" (at 0 3.81 0) (effects (font (size 1.27 1.27))))
      (property "Value" "D" (at 0 -3.81 0) (effects (font (size 1.27 1.27))))
      (property "Footprint" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
      (property "Datasheet" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
      (property "Description" "" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
      (symbol "D_1_1"
        (rectangle (start -2.54 1.27) (end 2.54 -1.27) (stroke (width 0) (type default)) (fill (type none)))
        (pin passive line (at -5.08 0 0) (length 2.54) (name "K" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
        (pin passive line (at 5.08 0 180) (length 2.54) (name "A" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27)))))
        (pin passive line (at 0 -5.08 90) (length 2.54) (name "K" (effects (font (size 1.27 1.27)))) (number "3" (effects (font (size 1.27 1.27))))))))'''

def prop(name, value, x, y, hide=False):
    h = " (hide yes)" if hide else ""
    return f'(property "{name}" "{value}" (at {x} {y} 0) (effects (font (size 1.27 1.27)){h}))'

def symbol(lib, ref, value, fp, x, y, unit, uuid, sheet):
    return f'''(symbol (lib_id "{lib}") (at {x} {y} 0) (unit {unit}) (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no)
    (uuid "{uuid}")
    {prop("Reference", ref, x, y - 5)}
    {prop("Value", value, x, y + 5)}
    {prop("Footprint", fp, x, y, True)}
    {prop("Datasheet", "", x, y, True)}
    {prop("Description", "", x, y, True)}
    (instances (project "units" (path "/{ROOT}/{sheet}" (reference "{ref}") (unit {unit})))))'''

def wire(points, uuid):
    # KiCad wires have two points: one wire per segment.
    out = []
    for i, (p, q) in enumerate(zip(points, points[1:])):
        out.append(f'(wire (pts (xy {p[0]} {p[1]}) (xy {q[0]} {q[1]})) (stroke (width 0) (type default)) (uuid "{uuid[:-2]}{i}{uuid[-1]}"))')
    return "\n  ".join(out)

def sheet_file(uuid, items):
    body = "\n  ".join(items)
    return f'''(kicad_sch (version 20231120) (generator "eeschema") (generator_version "8.0")
  (uuid "{uuid}")
  (paper "A4")
  {LIB}
  {body}
)
'''

a = sheet_file("10000000-0000-4000-8000-0000000000aa", [
    symbol("T:Dual", "J1", "Dual", "T:J", 100.33, 100.33, 1, "20000000-0000-4000-8000-000000000001", SA),
    symbol("T:D", "D1", "D", "T:D", 100.33, 120.65, 1, "20000000-0000-4000-8000-000000000002", SA),
    # J1 pin 1 to D1 pin 1: Net-(J1A-u) wins over Net-(D1-K-Pad1).
    wire([(95.25, 100.33), (95.25, 120.65)], "30000000-0000-4000-8000-000000000001"),
    # J1 pin 2 is marked as not connected.
    '(no_connect (at 105.41 100.33) (uuid "30000000-0000-4000-8000-000000000002"))',
    # D1 pin 2 to D1 pin 3.
    wire([(105.41, 120.65), (105.41, 125.73), (100.33, 125.73)], "30000000-0000-4000-8000-000000000003"),
])
b = sheet_file("10000000-0000-4000-8000-0000000000bb", [
    symbol("T:Dual", "J1", "Dual", "T:J", 100.33, 100.33, 2, "20000000-0000-4000-8000-000000000003", SB),
    symbol("T:D", "D2", "D", "T:D", 100.33, 120.65, 1, "20000000-0000-4000-8000-000000000004", SB),
    # J1 pin 3 to D2 pin 2: Net-(D2-A) sorts before Net-(J1B-u).
    wire([(95.25, 100.33), (95.25, 110.49), (105.41, 110.49), (105.41, 120.65)], "30000000-0000-4000-8000-000000000004"),
    # D2 pin 1 to D2 pin 3: both are K, so Net-(D2-K-Pad1).
    wire([(95.25, 120.65), (95.25, 125.73), (100.33, 125.73)], "30000000-0000-4000-8000-000000000005"),
    # J1 pin 4 is left open (no flag), with a wire stub.
    wire([(105.41, 100.33), (110.49, 100.33)], "30000000-0000-4000-8000-000000000006"),
])
def sheet_symbol(uuid, name, file, x, page):
    return f'''(sheet (at {x} 50.8) (size 20.32 10.16) (fields_autoplaced yes)
    (stroke (width 0.1524) (type solid)) (fill (color 0 0 0 0.0000))
    (uuid "{uuid}")
    (property "Sheetname" "{name}" (at {x} 50.0884 0) (effects (font (size 1.27 1.27)) (justify left bottom)))
    (property "Sheetfile" "{file}" (at {x} 61.5446 0) (effects (font (size 1.27 1.27)) (justify left top)))
    (instances (project "units" (path "/{ROOT}" (page "{page}")))))'''
root = f'''(kicad_sch (version 20231120) (generator "eeschema") (generator_version "8.0")
  (uuid "{ROOT}")
  (paper "A4")
  (lib_symbols)
  {sheet_symbol(SA, "A", "a.kicad_sch", 50.8, 2)}
  {sheet_symbol(SB, "B", "b.kicad_sch", 101.6, 3)}
  (sheet_instances (path "/" (page "1")))
)
'''
for name, text in (("units.kicad_sch", root), ("a.kicad_sch", a), ("b.kicad_sch", b)):
    open(os.path.join(out, name), "w").write(text)
open(os.path.join(out, "units.kicad_pro"), "w").write('{"meta": {"filename": "units.kicad_pro", "version": 1}}\n')

# The board, with the nets KiCad gives the pads (see units.net).
NETS = {
    ("J1", "1"): "Net-(J1A-u)", ("D1", "1"): "Net-(J1A-u)",
    ("J1", "2"): "unconnected-(J1A-o-Pad2)",
    ("D1", "2"): "Net-(D1-A)", ("D1", "3"): "Net-(D1-A)",
    ("J1", "3"): "Net-(D2-A)", ("D2", "2"): "Net-(D2-A)",
    ("D2", "1"): "Net-(D2-K-Pad1)", ("D2", "3"): "Net-(D2-K-Pad1)",
    ("J1", "4"): "unconnected-(J1B-o-Pad4)",
}
def footprint(lib, ref, value, x, path, sheet, file, pads, n):
    pad_text = " ".join(
        f'(pad "{num}" smd rect (at {i * 2.54 - 3.81} 0 0) (size 1.5 1.5) (layers "F.Cu" "F.Paste" "F.Mask") (net "{NETS[(ref, num)]}") (uuid "40000000-0000-4000-8000-0000000{n}{i:02d}0"))'
        for i, num in enumerate(pads))
    return f'''  (footprint "{lib}" (layer "F.Cu") (uuid "40000000-0000-4000-8000-0000000{n}0000") (at {x} 110 0)
    (property "Reference" "{ref}" (at 0 -2.5 0) (layer "F.SilkS") (uuid "40000000-0000-4000-8000-0000000{n}0001") (effects (font (size 1 1) (thickness 0.15))))
    (property "Value" "{value}" (at 0 2.5 0) (layer "F.Fab") (uuid "40000000-0000-4000-8000-0000000{n}0002") (effects (font (size 1 1) (thickness 0.15))))
    (path "{path}") (sheetname "/{sheet}/") (sheetfile "{file}")
    (attr smd)
    {pad_text})
'''
board = f'''(kicad_pcb
  (version 20260206)
  (generator "pcbnew")
  (generator_version "10.0")
  (general (thickness 1.6) (legacy_teardrops no))
  (paper "A4")
  (layers
    (0 "F.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user) (15 "B.Paste" user)
    (5 "F.SilkS" user "F.Silkscreen") (7 "B.SilkS" user "B.Silkscreen") (1 "F.Mask" user) (3 "B.Mask" user)
    (25 "Edge.Cuts" user) (31 "F.CrtYd" user "F.Courtyard") (29 "B.CrtYd" user "B.Courtyard")
    (35 "F.Fab" user) (33 "B.Fab" user))
  (setup (pad_to_mask_clearance 0))
{footprint("T:J", "J1", "Dual", 110, f"/{SA}/20000000-0000-4000-8000-000000000001", "A", "a.kicad_sch", ["1", "2", "3", "4"], 1)}
{footprint("T:D", "D1", "D", 120, f"/{SA}/20000000-0000-4000-8000-000000000002", "A", "a.kicad_sch", ["1", "2", "3"], 2)}
{footprint("T:D", "D2", "D", 130, f"/{SB}/20000000-0000-4000-8000-000000000004", "B", "b.kicad_sch", ["1", "2", "3"], 3)}
  (gr_rect (start 100 100) (end 140 120) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "40000000-0000-4000-8000-000000009999"))
  (embedded_fonts no)
)
'''
open(os.path.join(out, "units.kicad_pcb"), "w").write(board)
