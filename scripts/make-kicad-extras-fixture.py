#!/usr/bin/env python3
"""Generates the synthetic KiCad test board `crates/ew-kicad/tests/fixtures/extras`.

Made with KiCad's own Python module, so the file is written exactly as
KiCad writes it: chamfered pads, a custom pad of several shapes, a padstack
with a shape per inner layer, a keep-out area inside a footprint (placed
turned and on the bottom), a net tie, a text box and a table. Everything
is made up for tests.

Run with the Python that comes with KiCad 10, from the repository root:
`/Applications/KiCad/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3
scripts/make-kicad-extras-fixture.py`. The schematic `extras.kicad_sch` is
written as text; `kicad-cli sch upgrade` then saves it as KiCad does.
"""

import os
import subprocess

import pcbnew

OUT = "crates/ew-kicad/tests/fixtures/extras"
os.makedirs(OUT, exist_ok=True)
mm = pcbnew.FromMM
# KiCad's RECT_CHAMFER_POSITIONS (not exported to Python).
TOP_LEFT, TOP_RIGHT, BOTTOM_LEFT, BOTTOM_RIGHT = 1, 2, 4, 8


def v(x, y):
    return pcbnew.VECTOR2I(mm(x), mm(y))


board = pcbnew.BOARD()
board.SetCopperLayerCount(4)
nets = {}
for name in ["A", "B", "GND"]:
    net = pcbnew.NETINFO_ITEM(board, name)
    board.Add(net)
    nets[name] = net

# The board outline.
outline = pcbnew.PCB_SHAPE(board)
outline.SetShape(pcbnew.SHAPE_T_RECT)
outline.SetStart(v(0, 0))
outline.SetEnd(v(80, 60))
outline.SetLayer(pcbnew.Edge_Cuts)
outline.SetWidth(mm(0.1))
board.Add(outline)


def footprint(name, x, y, angle=0.0):
    fp = pcbnew.FOOTPRINT(board)
    fp.SetFPID(pcbnew.LIB_ID("Extras", name))
    fp.SetReference(name)
    fp.SetValue(name)
    board.Add(fp)
    fp.SetPosition(v(x, y))
    fp.SetOrientationDegrees(angle)
    return fp


def pad(fp, number, x, y, w, h, shape=pcbnew.PAD_SHAPE_RECT, net=None):
    p = pcbnew.PAD(fp)
    p.SetNumber(number)
    p.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
    p.SetLayerSet(pcbnew.PAD.SMDMask())
    p.SetShape(pcbnew.F_Cu, shape)
    p.SetSize(pcbnew.F_Cu, v(w, h))
    fp.Add(p)
    p.SetFPRelativePosition(v(x, y))
    if net is not None:
        p.SetNet(nets[net])
    return p


# 1. Chamfered pads: a rectangle with two cut corners, a rounded rectangle
#    with one.
c = footprint("CHAMFER", 10, 10)
p = pad(c, "1", -1.5, 0, 2, 1.5, pcbnew.PAD_SHAPE_CHAMFERED_RECT)
p.SetChamferRectRatio(pcbnew.F_Cu, 0.25)
p.SetChamferPositions(pcbnew.F_Cu, TOP_LEFT | BOTTOM_RIGHT)
p = pad(c, "2", 1.5, 0, 2, 1.5, pcbnew.PAD_SHAPE_CHAMFERED_RECT)
p.SetChamferRectRatio(pcbnew.F_Cu, 0.2)
p.SetChamferPositions(pcbnew.F_Cu, TOP_RIGHT)
p.SetRoundRectRadiusRatio(pcbnew.F_Cu, 0.25)

# 2. A custom pad of several shapes: the anchor, a polygon, a circle and a
#    wide line.
u = footprint("CUSTOM", 25, 10)
p = pad(u, "1", 0, 0, 1, 1, pcbnew.PAD_SHAPE_CUSTOM)
p.SetAnchorPadShape(pcbnew.F_Cu, pcbnew.PAD_SHAPE_RECT)
poly = pcbnew.PCB_SHAPE(None, pcbnew.SHAPE_T_POLY)
poly.SetPolyPoints([v(x, y) for x, y in [(0, -0.5), (2, -0.5), (2, 0.5), (0, 0.5)]])
poly.SetFilled(True)
poly.SetWidth(0)
p.AddPrimitiveShape(pcbnew.F_Cu, poly)
circle = pcbnew.PCB_SHAPE(None, pcbnew.SHAPE_T_CIRCLE)
circle.SetCenter(v(2, 0))
circle.SetEnd(v(2.8, 0))
circle.SetFilled(True)
circle.SetWidth(0)
p.AddPrimitiveShape(pcbnew.F_Cu, circle)
line = pcbnew.PCB_SHAPE(None, pcbnew.SHAPE_T_SEGMENT)
line.SetStart(v(0, 0))
line.SetEnd(v(0, 2))
line.SetWidth(mm(0.6))
p.AddPrimitiveShape(pcbnew.F_Cu, line)

# 3. A through-hole pad with its own shape on every copper layer.
s = footprint("STACK", 40, 10)
p = pcbnew.PAD(s)
p.SetNumber("1")
p.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
p.SetLayerSet(pcbnew.PAD.PTHMask())
p.Padstack().SetMode(pcbnew.PADSTACK.MODE_CUSTOM)
p.SetDrillSize(v(0.8, 0.8))
for layer, shape, size in [
    (pcbnew.F_Cu, pcbnew.PAD_SHAPE_RECT, (1.8, 1.8)),
    (pcbnew.In1_Cu, pcbnew.PAD_SHAPE_CIRCLE, (1.2, 1.2)),
    (pcbnew.In2_Cu, pcbnew.PAD_SHAPE_CIRCLE, (1.6, 1.6)),
    (pcbnew.B_Cu, pcbnew.PAD_SHAPE_OVAL, (2.4, 1.6)),
]:
    p.SetShape(layer, shape)
    p.SetSize(layer, v(*size))
s.Add(p)
p.SetFPRelativePosition(v(0, 0))


# 4. A keep-out area inside a footprint, placed turned and on the bottom.
def antenna(name, x, y, angle, bottom):
    a = footprint(name, x, y)
    pad(a, "1", 0, 2, 1, 1)
    zone = pcbnew.ZONE(a)
    zone.SetIsRuleArea(True)
    zone.SetDoNotAllowTracks(True)
    zone.SetDoNotAllowVias(True)
    zone.SetDoNotAllowPads(False)
    zone.SetDoNotAllowZoneFills(True)
    zone.SetDoNotAllowFootprints(True)
    zone.SetLayerSet(pcbnew.LSET.AllCuMask())
    zone.SetZoneName("Antenna")
    ring = zone.Outline()
    ring.NewOutline()
    for px, py in [(-4, -1), (4, -1), (4, -6), (-4, -6)]:
        ring.Append(mm(x + px), mm(y + py))
    a.Add(zone)
    a.SetOrientationDegrees(angle)
    if bottom:
        a.Flip(a.GetPosition(), pcbnew.FLIP_DIRECTION_LEFT_RIGHT)
    return a


antenna("ANT1", 15, 35, 90, False)
antenna("ANT2", 35, 35, 30, True)

# 5. A net tie: two pads of two nets joined by copper of the footprint.
t = footprint("TIE", 55, 35)
pad(t, "1", -0.6, 0, 0.6, 0.6, pcbnew.PAD_SHAPE_CIRCLE, "A")
pad(t, "2", 0.6, 0, 0.6, 0.6, pcbnew.PAD_SHAPE_CIRCLE, "B")
bridge = pcbnew.PCB_SHAPE(t, pcbnew.SHAPE_T_SEGMENT)
bridge.SetLayer(pcbnew.F_Cu)
bridge.SetStart(v(54.4, 35))
bridge.SetEnd(v(55.6, 35))
bridge.SetWidth(mm(0.3))
t.Add(bridge)
t.AddNetTiePadGroup("1, 2")

# 6. A text box with a border and a table on the silkscreen.
box = pcbnew.PCB_TEXTBOX(board)
box.SetLayer(pcbnew.F_SilkS)
box.SetStart(v(50, 5))
box.SetEnd(v(75, 15))
box.SetText("Made up for tests: a text box with a border")
box.SetBorderEnabled(True)
box.SetBorderWidth(mm(0.15))
box.SetTextSize(v(1, 1))
box.SetTextThickness(mm(0.15))
board.Add(box)

PCB = os.path.join(OUT, "extras.kicad_pcb")
board.Save(PCB)

# The Python module cannot make table cells: the table is written as text,
# then `kicad-cli pcb upgrade` reads it and saves the board as KiCad does.
CELLS = [
    ("Rev", 50, 45, 60, 49),
    ("Date", 60, 45, 80, 49),
    ("A", 50, 49, 60, 53),
    ("2026-12-07", 60, 49, 80, 53),
]
STROKE = "(stroke (width 0.1) (type solid))"
FONT = "(effects (font (size 1 1) (thickness 0.15)) (justify left top))"
cells = "".join(
    f'(table_cell "{text}" (start {x0} {y0}) (end {x1} {y1}) (margins 0.5 0.5 0.5 0.5)'
    f' (span 1 1) (layer "F.SilkS") {FONT})'
    for text, x0, y0, x1, y1 in CELLS
)
TABLE = (
    f'(table (column_count 2) (layer "F.SilkS") (border (external yes) (header yes) {STROKE})'
    f" (separators (rows yes) (cols yes) {STROKE}) (column_widths 10 20) (row_heights 4 4)"
    f" (cells {cells}))"
)
text = open(PCB).read().rstrip()
assert text.endswith(")")
open(PCB, "w").write(text[:-1] + TABLE + ")\n")
CLI = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli"
subprocess.run([CLI, "pcb", "upgrade", "--force", PCB], check=True)

# The schematic: a text box, a table and dashed lines, written as text and
# saved again by `kicad-cli sch upgrade`.
SCH = os.path.join(OUT, "extras.kicad_sch")
FONT_SCH = "(effects (font (size 1.27 1.27)) (justify left top))"
MARGINS = "(margins 0.9525 0.9525 0.9525 0.9525)"
STROKE_SCH = "(stroke (width 0) (type solid))"
sch_cells = "".join(
    f'(table_cell "{text}" (exclude_from_sim no) (at {x} {y} 0) (size {w} 5.08) {MARGINS}'
    f" (span 1 1) (fill (type none)) {FONT_SCH} (uuid \"{uuid}\"))"
    for text, x, y, w, uuid in [
        ("Signal", 101.6, 101.6, 20.32, "20000000-0000-4000-8000-000000000011"),
        ("Note", 121.92, 101.6, 30.48, "20000000-0000-4000-8000-000000000012"),
        ("SCL", 101.6, 106.68, 20.32, "20000000-0000-4000-8000-000000000013"),
        ("Pull-up on the board", 121.92, 106.68, 30.48, "20000000-0000-4000-8000-000000000014"),
    ]
)
open(SCH, "w").write(
    '(kicad_sch (version 20250114) (generator "eeschema") (generator_version "9.0")'
    ' (uuid "20000000-0000-4000-8000-000000000000") (paper "A4")'
    " (lib_symbols)"
    ' (text_box "A text box: made up for tests, with a line that is long enough to be wrapped"'
    " (exclude_from_sim no) (at 50.8 50.8 0) (size 50.8 15.24) " + MARGINS +
    " (stroke (width 0.2) (type dash)) (fill (type none)) " + FONT_SCH +
    ' (uuid "20000000-0000-4000-8000-000000000001"))'
    " (table (column_count 2)"
    " (border (external yes) (header yes) " + STROKE_SCH + ")"
    " (separators (rows yes) (cols yes) " + STROKE_SCH + ")"
    " (column_widths 20.32 30.48) (row_heights 5.08 5.08)"
    " (cells " + sch_cells + "))"
    " (rectangle (start 50.8 127) (end 101.6 152.4) (stroke (width 0.2) (type dash))"
    ' (fill (type none)) (uuid "20000000-0000-4000-8000-000000000002"))'
    " (polyline (pts (xy 127 127) (xy 152.4 127) (xy 152.4 152.4))"
    " (stroke (width 0.2) (type dash_dot)) (fill (type none))"
    ' (uuid "20000000-0000-4000-8000-000000000003"))'
    ' (sheet_instances (path "/" (page "1"))) (embedded_fonts no))\n'
)
subprocess.run([CLI, "sch", "upgrade", "--force", SCH], check=True)
for extra in ["extras.kicad_prl", "fp-info-cache"]:
    if os.path.exists(os.path.join(OUT, extra)):
        os.remove(os.path.join(OUT, extra))
