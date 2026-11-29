# ADR-0024: Exchange — ODB++, Gerber to board, version comparison

- **Status:** accepted
- **Date:** 2026-11-29
- **Milestone:** M23

## Context

M23 covers three exchange features chosen by the maintainer from the
comparison with Altium Designer, DipTrace and KiCad: an **ODB++ export** in
the output jobs, **Gerber to board** (manufacturing files back into an
editable board) and a **version comparison** of schematics and boards (two
files, two Git revisions, a file and its last save). None of them may need
other software, and each has to be checked automatically.

## Decision

### ODB++ after the specification, checked against KiCad

ODB++ is written after version 8.1 of the format specification, which
Siemens publishes; the details that matter — angles clockwise, pads first
rotated and then mirrored along x, islands clockwise and holes
counter-clockwise, symbol sizes in µm or mils, `eda/data` and component
references by index — were read from it, not guessed. KiCad 10, which
exports ODB++ too, serves as the reference for the structure.

The features come from the same plotted board art as Gerber and IPC-2581.
Pads become **standard symbols** by their geometry (a disc is `r`, a
stadium `oval`, a rectangle with or without rounded corners `rect…[xr…]`, at
any angle); trapezoids and custom pads become **user-defined symbols**, so a
pad stays a pad. `eda/data` links every pad, track, via and plane to its net
(subnets with feature ids), the component files link every pin to its
subnet, and the CAD netlist lists the probe points. The product model is
packed as a gzip-compressed tar file by a small ustar writer of our own (no
new dependency); ZIP and a plain folder are options. The board outline,
fabrication, courtyard and drawing layers are `MISC` document layers.

The check reads our own features back and rasterizes them: the copper of a
test board with every kind of pad matches the exact copper; KiCad's model of
the example board has the same parts, nets, netlist points and feature
counts per layer.

### Gerber to board: recognise, don't guess, where the files say it

The reader of the Gerber viewer learned to keep **primitives** — draws,
flashes, regions — with their aperture, the X2 aperture function and the
object attributes (`.N`, `.P`, `.C`), and the Excellon reader the tool
function of each hole. The conversion then uses what the files say first
and heuristics only where they are silent:

- **Roles** of files from the X2 file function, else from the names of
  Altium/Protel, KiCad and Eagle; the user can change each one.
- **Pads** are fitted to the copper of a flash: the exact extent along the
  longest straight side and the area give circle, oval, rectangle or rounded
  rectangle (with its corner radius); anything else becomes a custom pad.
  KiCad's rounded-rectangle macros become rounded rectangles again.
- A **plated hole** is a via if its copper says `ViaPad`, its tool
  `ViaDrill` or the netlist `VIA`; a through-hole pad if its copper belongs
  to a part; only then a size heuristic. Only copper centred on the hole
  belongs to it, so a via in a part's pad leaves the pad a pad.
- **Nets** come from the copper that touches (per layer with an R-tree,
  through holes between layers). Their names are the X2 net attributes,
  else the IPC-D-356 netlist, else made from the first pad; copper that
  joins differently named nets is reported as a short.
- **Parts** group the pads by designator (X2 `.P` or the netlist);
  without either, every pad is its own part, which is honest and easy to
  regroup.
- Copper regions become **zones** that keep the copper of the files as
  their fill until they are filled again; mask and paste openings over pads
  become the pads' margins.

The result is a new project, like the KiCad and Eagle imports, with a
report. The round trip — our Gerber, drill and netlist files back into a
board — gives the same tracks, vias, pads and nets and the same copper
pixel by pixel, which is the automated check. Writing it found a real bug:
outlines drawn without a width (Eagle's dimension layer) were left out of
the Gerber profile; they are now plotted with a 0.1 mm pen.

### Version comparison by object identity

Every object of the file format has a stable id, so two versions are
compared **by id**, field by field, on the JSON of the documents: an object
in one version only is added or removed, one in both with different fields
is changed (with the field names). This works for every document kind
without per-kind code and does not depend on the order in the files. The
areas for the view come from the scenes of both versions (the object table
the viewer uses for picking), so a moved part shows where it is and where
it was, and a removed one where it was.

Git revisions are read in the main process with isomorphic-git (already used
for GitHub, no Git installation needed) and passed to the engine as text;
this works for every local repository and does not depend on the GitHub
switch. The engine never runs Git itself. On the command line, `ewerk diff`
compares two files and takes Git revisions through the shell
(`<(git show REV:path)`).

## Consequences

- Board makers and assembly houses get ODB++ from the output job; it is in
  no preset, because the presets follow what the makers ask for first.
- Boards whose CAD data is lost can be edited again. Plain Gerber files
  without attributes and without a netlist give parts of one pad and made-up
  net names; the report says so and names the remedy (the netlist).
- Footprints of imported boards have pads only; the silkscreen is a drawing
  of the board. Matching them to library footprints is left for later.
- The comparison shows one drawing (the newer version) with the old places
  marked; a side-by-side view of both versions and comparing whole projects
  are candidates for later milestones.
