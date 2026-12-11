# Changelog

All notable changes to ElectronicWerk are documented in this file. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the
project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.28.0] - 2026-12-11

### Added

- **Library picker**: symbols and footprints of the installed base library
  can be taken straight from the library editors. A library button next to
  a symbol's default footprint and next to a component's symbol and
  footprint searches the base library with a preview and copies the chosen
  entry into the project library.
- **New library items start the way you need them**: empty, as a box around
  a pasted pin list (supply pins on top, ground at the bottom, inputs left,
  outputs right; the layout of the part generator), copied from the base
  library under a name of your choice, or from the footprint wizard
  (`libedit.create` takes `pins`).
- **Item menu and keys in the library editor**: a right-click on an item
  renames, duplicates, copies the name or deletes it, and opens a
  component's symbol or footprint; <kbd>F2</kbd>, <kbd>Ctrl</kbd>+<kbd>D</kbd>,
  <kbd>Del</kbd> and the arrow keys work in the list.
- The component editor's preview names the pins of the symbol.
- `e2e/view3d-benchmark.spec.ts` and `crates/ew-core/tests/board3d_profile.rs`
  measure the 3D view and its live updates on a real project.

### Changed

- **Faster live 3D**: the board comes to the 3D view in tiles, each with a
  fingerprint of its content. After an edit only the tiles that changed are
  built and sent (`board3d.scene` takes `known`), and pours have tiles of
  their own. The layers have no normals (the view shades their flat faces
  itself), and the copper's walls share the corners of its faces. On a
  through-hole board with 600 parts a turned part sends about 1 MB instead
  of 145 MB, and the layers follow in 0.2 to 0.3 s instead of 0.8 s; small
  boards follow in well under 0.1 s.
- **Faster layout editor on boards with large pours**: the triangles of
  large polygons are kept between updates. A pour with a thousand holes no
  longer costs a third of a second after every edit (335 → 29 ms for the
  board above).
- The library editor's list is tidier: **From datasheet** is shorter, and
  **Duplicate** and **Delete** sit beside the search field.

### Fixed

- The 3D view showed white triangles on large boards while it turned:
  copper flashed through the solder mask and the mask through the
  silkscreen, because the depth buffer could no longer tell layers a few
  micrometres apart. The view now fits the depth range to the board before
  every frame and draws the mask, silkscreen and paste slightly ahead of the
  layers under them.

## [0.27.0] - 2026-12-07

### Added

- **Manufacturability checks** in the design rules check: acid traps (tracks
  of a net meeting at less than 90°), copper slivers in pours, solder mask
  webs between pads of different nets that are too narrow to be made, holes
  too small for the board thickness (aspect ratio) and silkscreen text too
  small to read. Their limits are new board minimums.
- **Board makers** in the design rules: the values of the standard service
  of JLCPCB, PCBWay, AISLER, Eurocircuits and OSH Park become the board
  minimums in one step (`pcb.makers` in the engine).
- **Net ties**: footprints can join different nets on purpose (a star point,
  the sense lines of a shunt) with net tie pad groups, set in the footprint
  editor or read from KiCad; their pads may touch.
- **Keep-out areas of footprints**: they move, turn and change sides with
  the part, and the design rules check, the router, the autorouter, the zone
  filler and the Specctra export respect them. The part's own pads may lie
  in them.
- **KiCad import**: chamfered pads keep their exact outline; custom pads are
  the union of all their shapes; padstacks keep a shape per inner layer;
  keep-out areas and net ties of footprints come over (copper zones of
  footprints become zones of the board); text boxes and tables of sheets,
  symbols, boards and footprints become texts and lines, wrapped as KiCad
  wraps them; zones on all copper layers (`*.Cu`) include the inner layers.
  The export writes keep-out areas, net ties and per-layer padstacks back.
- **Sheets**: dashed, dotted and dash-dot lines are drawn in their style (on
  screen and in prints), and the frame has zone references (numbers along
  the top and bottom, letters down the sides).
- **Rigid-flex boards**: flexible parts drawn on the board (Tools →
  Flexible part…) with their own copper layers and thickness. The design
  rules check finds copper on layers a flexible part lacks, holes and parts
  in it, sharp track corners in it, and pads and vias near its edge; pours
  stop at it on the other layers; the 3D view shows it as a thin polyimide
  strip. `ewerk synth rigidflex` makes a demo board.
- **Plugins**: JavaScript plugins add commands to the command palette. Each
  runs in a sandbox of its own (no internet, no files, no Node.js) and calls
  the engine only as its permissions allow — read the open project, or also
  edit it (each change one undo step). Installed from a folder in the
  settings after their permissions are shown; switched on and off, removed.
  An example plugin is in `examples/plugins/part-tools`.

### Changed

- Electron 45.6.1 and the current patch versions of the build and test
  tools and of the Rust crates.

### Fixed

- KiCad zones and rule areas on `*.Cu` were imported on the outer layers
  only.
- A pad lying wholly inside a keep-out area was not reported by the design
  rules check.
- Adding a copper zone, keep-out area or flexible part now has a readable
  name in the undo history.

## [0.26.0] - 2026-12-07

### Added

- **Rendered pictures** of the 3D view (the picture button): Full HD, QHD,
  4K, square or twice the view, a transparent or coloured background, soft
  shadows on each other and on the floor, smooth edges from many passes and
  a filmic tone curve; saved as PNG.
- **Tutorial**: _Your first board_ takes a newcomer from an empty project to
  the files for the board maker — parts from the catalog, wires and power
  ports, the electrical rules check, the board update, a track by hand, a
  ground zone, the autorouter, the design rules check, the 3D view and the
  output job — with a picture for every step.
- **Screen videos**: the tutorial in three parts and the KiCad import, with
  the pointer, the pressed keys and a caption for every step. They are
  recorded from the real app (`npm run docs:videos`).
- **Documentation by topic**: the guide's pages are grouped into basics,
  schematic, parts and libraries, board layout, routing, rules and checks,
  manufacturing, 3D and mechanics, and exchange; the home page shows what
  ElectronicWerk does today.
- **Context menu** in the schematic and layout editors: a right click (or
  the menu key, Shift+F10) offers what can be done with the selection or at
  the pointer — rotate, mirror or flip, lock, highlight the net, copy,
  delete; on empty space paste, the tools, the board update, arranging, the
  checks — each with its key. Dragging with the right button still moves the
  view.
- **Basic parts by value**: typing `10k 0603`, `100n`, `10uH 1206` or
  `LED red` in the schematic's **Add symbol** dialog offers the part with
  its value and package, made in the project library without the base
  library (engine: `library.quickPart`).
- **Packages for the starter symbols**: a new project's `R`, `C`, `LED`,
  `L`, `D`, `C_Polarized`, `Q_NPN_BCE` and connectors come with a package
  from the footprint wizard, so a first board needs no base library.
- **Arrange the parts on the board** (Tools menu, context menu, command
  palette): parts outside the outline go onto the board in rows, connected
  parts next to each other and around the parts already placed.
- **Your first board**: a guide on a new board with five steps from the
  board update to a clean design rules check, ticked off by themselves.
- **Keyboard overview**: <kbd>?</kbd> on the drawing lists every key of the
  editor, with the keys set in the settings.
- **Favourites and recently used parts** in the part catalog (a star next
  to a part's name); the catalog's footprint preview leaves out `REF**` and
  the value.
- **Copy, cut, paste and duplicate in the layout editor** (Ctrl/⌘+C, X,
  V, D and the context menu; engine: `pcb.copy`, `pcb.paste`): tracks, vias
  and zones keep their nets, pasted footprints get the next free
  designator and become parts of the board alone.
- **Parts table**: every part of the schematic in one table — value,
  footprint, manufacturer, part number, further fields, DNP and BOM flags —
  with equal parts grouped into one row; edits go in together as one undo
  step (engine: `design.setMany`; `design.components` now lists properties
  and flags).
- **Prices and stock** from Mouser and DigiKey in the parts table, with your
  own API keys (kept encrypted by the main process): the best offer per part
  for the number of boards, its stock, unit price and total.
- **Parametric search** in the part catalog: pins from – to, package,
  SMD or THT, and the voltage and current named in the descriptions (engine:
  `library.search` with `pinsMin`, `pinsMax`, `package`, `partMounting`,
  `voltageMin`, `voltageMax`, `currentMin`, `currentMax`).
- **Bodies for parts without a 3D model** in the 3D view, made from the
  footprint: chips with end caps, gull-wing and no-lead packages, ball
  grids, DIP and TO packages, blocks for connectors (engine:
  `board3d.packageMesh`).
- **Power distribution analysis**: the DC voltage drop of a supply net from
  its source pad to the parts, over tracks, vias, through-hole pads and
  zones; tracks and vias that carry more than IPC-2152 allows, the densest
  zone current, and a picture of the drop on every layer. Ground and
  negative nets show the rise of their pins. The setting is kept with the
  board (Tools → Power distribution; `pcb.powerPads`, `pcb.powerAnalysis`;
  `ewerk synth power` makes a demo board).
- **Interactive BOM** for assembling by hand: one HTML file with the table
  next to the top and bottom of the board; a line highlights its parts, a
  part finds its line, placed lines are ticked off and kept, with a filter
  and keys. A new format of the bill of materials output.
- **Basic parts by part number**: `BC847`, `2N3904`, `BC547`, `2N7002`,
  `AO3401`, `1N4148W`, `SS14` and other common transistors and diodes come
  with the pin order of their package (new transistor and MOSFET symbols,
  SOD-123, SOD-323, SMA and SMB in the footprint wizard).
- **Alignment guides** in the layout editor: a part moved with the mouse
  snaps to the edges and centres of the other parts, with a guide line.
- **Split view**: a sheet and its board side by side, both editable.
- **Pin and gate swapping** on the board, with the schematic following in
  the same undo step: equal units of a part swap places, two pins swap their
  nets (engine: `design.gates`, `design.swapGates`, `design.swapPins`).
- **Buses with members**: a label `D[0..7]`, `{SDA SCL}` or `I2C{SDA SCL}`
  carries its members across sheets — a hierarchical bus label through the
  sheet pin of the same name, a global one to every sheet that has it.
- **Panel widths**: the project tree and the layers and properties panel get
  wider or narrower by dragging their edge (kept on this computer).
- **Learn** on the start screen: the tutorial, the documentation and a
  reminder of the context menu and <kbd>?</kbd>.

### Changed

- The router's options (corners, arcs, walk around or shove, via type)
  show in the toolbar only while a routing tool is active.
- `design.place` lists where each pin ends (`at`, in mm).
- The layout editor's toolbar keeps the buttons used all the time; setup,
  placement, routing and import tools moved into a **Tools** menu with their
  names, in groups (the toolbar needed three rows at 1280 pixels).
- The hint of the active tool shows in full in a bar at the bottom of the
  drawing instead of being cut off in the status line; it mentions the
  context menu and <kbd>?</kbd>.
- The layer list beside the drawing folds away (and is shorter), so the
  properties below it have room.
- The number of open duplicate decisions in the library no longer shows as
  a warning badge; the catalog works without them.
- The autorouter leaves out end segments shorter than half the track width
  (stubs of a few micrometres at pads and vias); the track's round end still
  covers the pad centre.

- The minimum silkscreen line width of new projects and of the board-maker
  presets is 0.12 mm, the width of KiCad's library footprints, so stock
  parts raise no warning in the design rules check.
- Saving and placing a part from the catalog show no message any more (the
  header says _All changes saved_; the part hangs at the pointer). The
  messages piled up over the drawing area and caught clicks meant for it.
- A dialog taller than the window scrolls its content; its title and
  buttons stay in view.
- A part grabbed at a pad or a text follows the pointer as a whole while it
  is dragged (only the pad or text did, although the whole part moved).

### Fixed

- Parts the engine cannot make a 3D body for (mounting holes) no longer
  count as missing models in the 3D view.
- The Gerber viewer shows the Gerber files of the output folder when the
  last run generated only other outputs.
- A click and Enter right after it could lose a track, and a fast second
  click could lose a wire: an edit asked for while another one ran was
  dropped. Edits now wait for each other.
- Messages over the drawing caught clicks for six seconds; they let them
  through now (only their close button and error messages take clicks).
- After the board update the new parts were selected, so dragging one
  moved all of them; the view now shows them without selecting them.
- With display scaling or a narrow window, the system editor shows its
  list above the table of cables, and the catalog's search hint fits.
- The board update placed new parts above the board, not below it as it
  says.
- After the board update, the new parts were outside the view: the home
  view (**Fit**) now takes in parts beside the board.
- A click near a pin end did not end the wire, although the wire snapped to
  the pin: what lies at the snapped point counts now.
- The part catalog offered no 2.54 mm pin header for the connectors of
  KiCad's `Connector` library (`Conn_01x02_Pin`, `…_Socket`): their common
  packages come first now, a socket's socket first.

## [0.25.0] - 2026-12-02

Hardening on real designs, on the way to 1.0: a four-layer board of almost
700 parts comes over from KiCad one to one, and four new tools improve it —
the current capacity of tracks in the design rules check, widening tracks
where there is room, placing hidden designators and teardrops a hundred
times faster. Large boards check five times faster with a third less
memory, every reader survived 126,000 damaged files, and a walkthrough of
every workflow brought better contrast, keyboard use and wording.

### Added

- **KiCad custom rules**: the rules of a project's `.kicad_dru` file are
  imported into the design rules — conditions on net, net class, type,
  layer, designator and width, areas, the `(layer …)` clause, and the
  constraints track width, clearance, hole size, via diameter, annular
  width, hole to hole, edge clearance and creepage. Rules with functions or
  constraints that have no counterpart are named in the import report.
- **Rule language**: `A.intersectsCourtyard('U1')` is true for items that
  touch the courtyard of a part, as in KiCad.
- **Place designators**: a command (palette, `ewerk board designators`,
  `pcb.placeDesignators`) gives every hidden designator — or those of the
  selected parts — a readable place on the silkscreen beside its part or
  inside a large one, clear of pad openings, holes, silkscreen lines and
  texts and the board edge; the parts without room are named. On a real
  four-layer board it placed 215 of 225 hidden designators.
- **Widen tracks**: a command (palette, `ewerk board widen`,
  `pcb.widenTracks`) makes every track narrower than its net class width
  as wide as the clearances, the board edge, holes and keep-outs allow, up
  to that width, and fills the zones again — one step to undo. On a real
  four-layer board it took the tracks below 0.2 mm from 1.74 m to 0.14 m
  without a single new finding.
- **Current capacity of tracks**: net classes and custom rules take the
  highest current of their nets, and the new DRC check `track-current`
  reports every track that would get warmer than the allowed temperature
  rise (default 10 K, IPC-2152, by the copper thickness of its layer), with
  its temperature rise and the width it needs. The track width calculator
  and the check share one implementation.

### Changed

- **Large boards are faster and leaner**: the design rules check of a board
  of 5,000 parts takes 0.65 s instead of 1.6 s, of 20,000 parts with
  800,000 track segments 5 s instead of 25 s (a part was looked up by
  walking through all of them). The copper model and the connectivity of
  that board need 1.0 GB instead of 1.4 GB: connection points are kept
  inline, the list of copper items is sized at once and filled in waves,
  and touching pairs take 16 instead of 24 bytes.

### Fixed

- **KiCad import, one to one**: the units of a part that sit on different
  sheets (a terminal block of eight units, a hex inverter with its gates on
  two sheets) are one part again, with all their pins on the board. Nets
  without a label get the names KiCad gives them (`Net-(U1B-CLK)` with the
  unit letter, `Net-(D1-K-Pad3)` for a pin name used twice, pin names before
  pad numbers, `unconnected-(…)` for a pin on its own), and the footprints
  are linked to their parts, so **Update Board from Schematic** right after
  an import finds nothing to change. KiCad's `unconnected-(…)` nets on the
  board are no nets for the board check.
- **Zone fill**: a neck of exactly the minimum width stays in the fill, as
  in KiCad (it was cut off by the chord tolerance, which could leave a pad
  of the zone's net unconnected after filling again); the fill never grows
  beyond the area it may cover, and round corners around other fills keep
  the full clearance (they came up to 1 µm short).
- **Teardrops**: the pours are filled again together with the teardrops,
  so they make room for them (they used to trim the teardrops and then
  touch them), and making them is about 100 times faster on large boards
  (3,917 teardrops in 1.7 s instead of 170 s): the fill of a large pour is
  cut to the surroundings of each zone before it counts as an obstacle.
- **Accessibility** (from a walkthrough of every documented workflow in
  English and German, also with display scaling): status colours (saved,
  generated, OK, warnings, errors) and the text on coloured badges and
  buttons reach the WCAG AA contrast in the light and the dark theme; the
  command palette, the library filter and the system aliases have
  accessible names; the net class table no longer hides its last columns
  in German; keys in the project tree start from the row that has the
  focus, and a fast key no longer acts on the row before (Enter could fold
  a group instead of opening a sheet).
- **Singular and plural**: counts in about 130 English and German texts
  now take the right form — "1 warning", "1 track widened", "1 Warnung"
  instead of "1 warnings". The number fields of the enclosure panel and the
  cable length of systems look like every other field, and the pin table
  of the part generator keeps its buttons in view (the function column
  shortens instead).
- **Keyboard shortcuts**: the keys of every menu and window command — the
  command palette (also <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>),
  settings, zoom, full screen, hide, minimize, close and quit — can no
  longer be given to an editor command, where they clashed; the menu and
  the check take them from one list.
- **Damaged files** (found by the extended fuzz test, which now also covers
  Gerber to board, the IPC-D-356 reader, `.kicad_dru` rules, parts of
  several units and the version comparison): Gerber apertures, macros and
  drill tools of impossible size (beyond 1 m, or not a number) and
  coordinates beyond 100 m count as damage and no longer make Gerber to
  board hang; KiCad coordinates beyond 100 m are cut to that instead of
  overflowing later.
- **Board check**: a non-plated hole without a copper ring is a hole only,
  so zones keep the hole clearance from it, not the copper clearance. A
  track end whose round end overlaps other copper is connected, as in
  KiCad.

## [0.24.0] - 2026-11-29

Exchange: the whole board as an ODB++ product model for board makers,
manufacturing files back into an editable board, and a comparison of any
two versions of a sheet or board — the last save, another file or a Git
revision.

### Added

- **ODB++ export**: the output **ODB++** writes the whole board as an ODB++
  8.1 product model — the layer matrix with the stack-up, copper with nets,
  solder mask, paste, silkscreen, drills, outline, the parts of both sides
  and the netlist for the electrical test — as a TGZ file, a ZIP file or a
  folder, in millimetres or inches. See [ODB++](docs/guide/gerber-drill.md#odb).
- **Gerber files to a board** (start screen, **File → Import Gerber
  Files…**): Gerber, drill and IPC-D-356 files, also in a ZIP archive,
  become a new project with an editable board — tracks, pads, vias,
  through-hole pads, zones, mask and paste margins, silkscreen and outline.
  The nets follow from the copper that touches and take their names from
  the X2 attributes or the netlist; parts are grouped by designator; shorts
  in the files are reported. `ewerk import gerber` does the same on the
  command line. See [Gerber files to a board](docs/guide/gerber-import.md).
- **Version comparison** (**Compare versions** in the details of a sheet or
  board, or in the command palette): the open document, its last save,
  another file or any Git revision of the file, compared object by object —
  added, changed and removed objects listed and marked in colour on the
  drawing, moved ones also where they were. `ewerk diff` compares two files
  (also Git revisions through the shell). See
  [Comparing versions](docs/guide/compare.md).

### Fixed

- Board outlines drawn without a line width (Eagle's dimension layer) were
  missing from the Gerber profile file and other outputs; they are now
  plotted with a 0.1 mm pen.

## [0.23.0] - 2026-11-29

Layout routing: the routing aids of professional layout tools — arc tracks
and rounded corners, fan-out of BGA and QFN parts, bus routing of many nets
at once, and a built-in autorouter with rip-up and reroute. Every new track
bends at 45° unless the board allows 90°.

### Added

- **Arc tracks**: _Arc corners_ in the layout toolbar rounds the corners of
  new routes with arcs that touch both segments (radius next to it; smaller
  where the segments are short or other copper is close). **Round corners**
  rounds the corners of routed tracks — the selection, their nets or the
  whole board — and turns arcs back into corners. See
  [Arc tracks and rounded corners](docs/guide/arc-tracks.md).
- **Fan-out** of BGA, QFN and other parts: a short track and a via at every
  free pad of the selected parts — dog-bones diagonally out of every quarter
  of a ball grid, rows along the edges leading outwards with staggered vias
  where they do not fit side by side, vias in the pad (filled and capped,
  IPC-4761 type VII) where nothing else fits, and thermal vias in an exposed
  pad. Every via and track keeps the design rules; the summary lists what
  each part gets and which pads are left out, and why. See
  [Fan-out of BGA and QFN parts](docs/guide/fanout.md).
- **Bus routing** (<kbd>7</kbd>): click the pads of several nets one after
  another, then route them together — side by side at the clearance of
  their nets, in the order of their pads so they never cross, out of the row
  of pads and onto their lanes at 45°. A click on a pad of one of the nets
  at the far end lands every track on its own pad. See
  [Bus routing](docs/guide/bus-routing.md).
- **Built-in autorouter** (Autorouter → Built-in): routes the unrouted
  connections with 45° bends on the layers you choose, with vias between
  them, sizes and clearances from the design rules, locked tracks kept. A
  multi-layer A* search on occupancy grids finds the ways, every segment and
  via is checked against the real copper and every rule, and connections
  that find no way take others out of their way and route them again (rip-up
  and reroute). It runs in the background with its progress and can be
  stopped; the result goes in as one step, with the zones filled again.
  `ewerk board route` and the MCP tool `route_board` use it too (`--ripup`,
  `--no-vias`). See [Autorouter](docs/guide/autorouter.md).
- `ewerk synth routing`: a small demo board with a BGA, a QFN and headers
  for trying the routing aids.

### Changed

- The autorouter dialog has two tabs: the built-in autorouter and external
  autorouters through Specctra DSN/SES files.

## [0.22.0] - 2026-11-23

Layout construction: the aids of professional layout tools for building a
board — dimensions and a fabrication drawing, rooms, creepage for high
voltages, padstacks and via filling, and design blocks that carry a circuit
with its layout into other projects.

### Added

- **Dimensions and leaders** on the board (<kbd>Shift</kbd>+<kbd>D</kbd>):
  aligned, horizontal, vertical, radius and diameter dimensions that measure
  themselves, and leaders with a note; text with `{value}`, units, decimals,
  text size and layer in the properties. Imported from and exported to KiCad.
  See [Dimensions and leaders](docs/guide/dimensions.md).
- **Fabrication drawing** as an output (in the default fabrication job): the
  board outline with holes and dimensions at a fitting scale, the drill
  table, the layer stack-up and numbered notes from the board data (size,
  material, copper, finish, colours, smallest features, tolerances, IPC
  class) plus your own, as PDF or SVG. See
  [Fabrication drawing](docs/guide/fabrication-drawing.md).
- **Rooms** (<kbd>Shift</kbd>+<kbd>O</kbd>): named areas on the board. Place
  selected parts into a room in one step, make a room for the parts of each
  schematic sheet, move a room with its parts, and match rooms in custom
  rules with `A.inRoom('name')`. See [Rooms](docs/guide/rooms.md).
- **Creepage check** for high voltages: a custom rule asks for a creepage
  distance (from IEC 60664-1, IEC 62368-1, UL 840 …), and the design rules
  check measures the shortest path along the board surface, around slots,
  cut-outs and non-plated holes. See
  [Creepage for high voltages](docs/guide/creepage.md).
- **Padstacks:** through-hole pads can have another shape and size on the
  inner layers and on the back, set in the footprint editor; the checks,
  zone filling, the router, the screen and every output use the copper of
  each layer.
- **Via filling and covering** after IPC-4761 (types I to VII, from tented
  to filled and capped) per via: covered vias get no mask opening, the drill
  table counts every fill apart, the fabrication drawing adds notes, and a
  new check `via-in-pad` warns about vias in SMD pads that are not filled
  and capped. Padstacks and via protection are exchanged with KiCad 9. See
  [Padstacks and via filling](docs/guide/padstacks-and-via-filling.md).
- **Design blocks** (**Design blocks** in the schematic editor's tool bar):
  save a selection of a sheet with its library parts and its routed layout,
  and place it in any project — the schematic in a free area with new
  designators, missing library items added, the footprints with the
  schematic's nets at the block's positions and the tracks and vias copied,
  as one group below the board, in one undo step. See
  [Design blocks](docs/guide/design-blocks.md).
- Engine methods `pcb.addDimension`, `pcb.addRoom`, `pcb.placeInRoom`,
  `pcb.roomsFromSheets`, `block.list`, `block.save`, `block.place`,
  `block.delete`; the rule constraint `creepage` and the function `inRoom`;
  the output kind `fabricationDrawing`; the pad field `stack` and the via
  field `fill` in the file format.
- [ADR-0022](docs/adr/0022-layout-construction.md) records the decisions.

### Changed

- The default fabrication job has ten outputs: the fabrication drawing
  follows the drill map.
- Units of one part pasted together keep one designator also when it was
  free in the target.

## [0.21.0] - 2026-11-23

Everyday editing: the tools of Altium Designer and KiCad that save time
every day — selecting and editing many objects, nets at a glance, groups,
your own keys, calculators, and logos and QR codes on the board.

### Added

- **Selection filter** on sheets and boards: switch off kinds of objects
  (parts, tracks, vias, zones, texts, graphics; symbols, wires, labels …)
  so that clicks, boxes, lassos and Select all skip them. See
  [Selecting and editing many objects](docs/guide/selecting-and-editing.md).
- **Select similar** in the properties panel: select every object of the
  same kind that shares the ticked properties (layer and width of a track,
  footprint and value of a part …).
- **Editing many objects at once:** with several tracks, vias, footprints or
  texts selected, the properties panel changes all of them in one undo
  step; fields with different values are marked.
- **Net inspector** (**Nets** in the layout editor's tool bar): every net
  with its class, routed length, tracks, vias, pads and open connections;
  sort, filter, click to highlight, and set the class or colour of ticked
  nets. See [Net inspector and net colours](docs/guide/nets.md).
- **Net colours:** a net drawn in its colour on the copper of the board and
  on the wires and labels of the sheets; set it in the properties panel or
  the net inspector, switch all off with **Show net colours**. Saved in the
  project by net name.
- **Groups** of board objects (<kbd>Ctrl</kbd>/<kbd>⌘</kbd>+<kbd>G</kbd>,
  **Group** / **Ungroup** in the properties panel): a click selects the
  whole group, which moves, turns, flips and locks together.
- **Your own keyboard shortcuts:** every command of the layout and schematic
  editors can get another key in the settings; keys of the same editor
  and reserved keys are refused with a message. See
  [Keyboard shortcuts](docs/guide/keyboard-shortcuts.md#your-own-keys).
- **Calculators** (View → Calculators, the project bar, the command
  palette): voltage divider and regulator feedback resistors from an E
  series, E series values, track width and current after IPC-2152 (a fit of
  chart 5-2) or IPC-2221, via current, and the fusing current of tracks and
  vias (Onderdonk). See [Calculators](docs/guide/calculators.md).
- **Logos, pictures and QR codes** on silkscreen, copper or solder mask
  (**Logo or QR code** in the layout editor): pictures become black and
  white pixels with a threshold, invert and three levels of detail, bottom
  layers are mirrored; QR codes with error correction and a light border
  for silkscreen. See [Logos and QR codes](docs/guide/logos-and-qr-codes.md).
- Engine methods `document.similar`, `pcb.nets`, `schematic.netColors`,
  `calc.eSeries`, `calc.divider`, `calc.regulator`, `calc.track`,
  `calc.via`, `calc.fusing`, `pcb.addImage`, `pcb.addQrCode`, `pcb.qrCode`,
  and the `pcb.edit` operations `group` and `ungroup`.
- [ADR-0021](docs/adr/0021-everyday-editing.md) records the decisions.

### Changed

- Shapes drawn on copper layers count as copper without a net: the design
  rules check reports them when they come too close to copper of a net,
  zones keep their clearance around them, and the router avoids them.
- The tool palettes show the keys in use, including your own.

## [0.20.0] - 2026-11-22

The part catalog: complete parts in categories, basic parts with a choice
of their common packages, placed on the schematic with their footprint.

### Added

- **Part catalog** as the first tab of the library: complete parts — a
  symbol with its footprint and the footprint's 3D model. See
  [The part catalog](docs/guide/library.md#the-part-catalog).
- **Categories** in a tree with the number of parts in each: passive parts
  (resistors, capacitors, inductors, crystals, protection, filters),
  discrete semiconductors, integrated circuits by function (microcontrollers
  by vendor, power, analog, interfaces, logic, sensors …), RF, connectors,
  electromechanical parts, modules and mechanical parts. The search searches
  inside the chosen category.
- **Packages:** a part whose symbol names its footprint comes with it; a
  basic part (resistor, capacitor, inductor, LED, diode, crystal, fuse,
  generic pin header) offers the footprints that fit its KiCad footprint
  filters and pin count, the common ones first (0603, 0805, 0402, 1206 …;
  pin headers, sockets, JST XH/PH by row count).
- **Add to project** copies symbol, footprint and a component that ties
  them together into the project library; **Place in schematic** puts the
  part at the pointer with its footprint assigned.
- **Part catalog…** in the schematic's place dialog opens the catalog with
  the text typed there.
- Engine methods `library.categories`, `library.packages`,
  `library.addPart` and `category` in `library.search`;
  `ewerk library categories`, `ewerk library packages`,
  `ewerk library search --category`; MCP tools `list_part_categories` and
  `part_packages`.
- [ADR-0020](docs/adr/0020-part-catalog.md) records the decisions.

### Changed

- Library search: an entry named exactly like the search comes first
  (`LED` before the many LEDs whose description says "LED").
- Numbers in the library and the import dialogs follow the UI language
  (an English UI on a German system showed `22.733`).

### Fixed

- Rows of the library list could stay empty for good when the list moved
  while a page was loading.

## [0.19.1] - 2026-11-22

The remarks of the maintainer's first use after M18, and a thorough check
of stability, robustness, performance and the user interface.

### Added

- **Pad and net names** on the board (new layers _Pad and net names (top)_
  and _(bottom)_): every pad shows its number and its net, straight tracks
  their net, once they are large enough to read. Hide the layers to switch
  them off; they are never printed or plotted. See
  [Viewing sheets and boards](docs/guide/viewer.md#pad-and-net-names).
- **Mouse wheel zoom** setting: fine (8 %), normal (15 %) or coarse (30 %)
  per notch.
- Online parts: after **Search on SnapEDA / Ultra Librarian** in your own
  browser, ElectronicWerk watches the downloads folder for 30 minutes and
  offers downloaded parts for import.

### Changed

- Every window (the main window, 3D views and provider windows) starts
  **maximized**.
- Online parts search in **your own browser** by default; the window of the
  app is the second choice (the bot check of SnapEDA's website does not let
  embedded browsers through and kept asking whether you are human).
- After a route or a wire, the status line shows in green that **Esc** once
  more returns to the select tool.
- Mouse wheel zoom follows how far the wheel turned: one step per notch
  however many events it comes in (high-resolution wheels zoomed several
  steps per notch), a fast turn no longer runs far ahead of the picture, a
  wheel on macOS zooms instead of panning a little, and Ctrl+wheel no longer
  jumps.
- The German texts address the user as "du" throughout.

### Fixed

- Parts showed a placeholder of their library footprint (`Designator`,
  `REF**`, `>NAME` …) instead of their designator — in the editor, the
  prints and the **Gerber silkscreen**.
- Cut-off fields and texts: the pin and pad tables of the library editor
  and the net class table of the design rules ran out of their space, the
  remove buttons of the net patterns sat lower than their row, the system
  editor's cable fields were unstyled and its wire table too wide, and some
  German texts were cut off.
- Layer names: the pad properties and the DRC list showed keys such as
  `cu.top`; DRC messages in German contained English object names
  ("pad", "track", "net class").
- Number fields of the enclosure panel and the system editor follow the
  app's number format (they showed `12,54` in the English UI on a German
  system).
- **Robustness:** a damaged Gerber file could fill the memory (step and
  repeat, outline macros), a damaged PDF datasheet could make the part
  generator hang; a bug in an engine method no longer ends the engine and
  the open project but answers with an error.

### Quality

- Robustness test of every reader with mutated files (660,000 damaged
  inputs in the full campaign, a quick run in every CI build), a memory
  test of the UI, a performance budget of the online DRC on the L board,
  and a UI audit for cut-off controls in English and German.

## [0.19.0] - 2026-11-22

Systems of several boards: a shield on a carrier, a main board with its
front panel, boards joined by cables — with a connection check across the
boards before anything is built.

### Added

- **Systems** as documents of the project (new group _Systems_ in the
  project tree, `.ewsys` files in `systems/`): the boards that belong
  together and how they connect. Every change is one undo step. See
  [Systems of several boards](docs/guide/systems.md).
- **Boards of a system:** boards of this project, boards of **other
  projects** (stored relative to this project and read from their files
  whenever they change) and **reference designs** imported from KiCad or
  Eagle as their own project in `systems/references/`. Each board has a
  name, a quantity, a position and a rotation in the system, can be turned
  upside down and hidden.
- **Connections** of connectors that mate directly — stacked boards,
  board-to-board connectors — with the pins paired by number, as mirrored
  rows or by their position in 3D; a table of every pin pair with both
  signals and its status.
- **Stack:** places a board on the connector it mates with — turned so the
  pins lie on each other, at the height of the lower connector's model.
- **Cables and harnesses:** ends with a label, the connector they plug into
  (or a free end) and the cable's housing; wires from pin to pin with
  colour, gauge, signal and length; _Wire one to one_.
- **Connection check across the boards**, after every change of the system
  or any of its boards:
  - `system-mismatch` (error): mating pins or wire ends with different
    signals; exchanged pairs are reported once as **swapped**;
  - `system-power` (error): a supply meets a signal or another supply;
  - `system-missing` (warning): a signal meets an unconnected pin;
  - `system-pins` (warning): different pin counts, a pin without a partner;
  - `system-connector` (error): a board that cannot be read, a missing
    connector;
  - `system-cable` (warning): wires on missing or unconnected pins, signals
    without a wire;
  - `system-collision` (error) and `system-clearance` (warning): boards,
    parts and enclosures of different boards in 3D.

  Signals are compared without their sheet path and case; supplies are
  recognised by name or net class. Findings can be accepted;
  **signals with different names** can be declared the same (`BUTTON =
BTN`).

- **Rename a signal across boards:** _Use SDA on Shield_ renames the signal
  on that board and on every board of this project it reaches through
  connections and cables (nets and schematic labels) as one undo step, and
  names the boards of other projects to change there.
- **The system in 3D** in the system editor, with all tools of the 3D view;
  the whole system exported as **one STEP file**.
- **System outputs** into `outputs/<system>/`: a bill of materials of the
  whole system (parts times quantities, boards, cables, housings, wires by
  gauge and colour), the connection report (CSV and HTML), a wiring list per
  cable (CSV) and a **harness drawing** per cable (PDF and SVG).
- `ewerk system new|list|add-board|link|stack|check|outputs|export-3d`
  ([CLI reference](docs/reference/cli.md#ewerk-system)); `check` exits with
  1 on errors. `ewerk synth system` makes the example system _Station_ with
  three mistakes to find.
- Engine methods `system.*`
  ([engine API](docs/reference/engine-api.md#systems)) and MCP tools
  `system_info` and `system_check` for AI agents.
- [ADR-0019](docs/adr/0019-systems.md) records the decisions.

### Changed

- The number fields of the enclosure panel show numbers like every other
  field of the app (they followed the operating system's language, so an
  English app on a German system showed `12,54`); the arrow keys still step
  the value.

## [0.18.0] - 2026-11-22

The enclosure check: put the STEP files of the enclosure, lid, panels and
screws around the board in 3D and find collisions and too small clearances
while you lay out — before anything is built.

### Added

- **Mechanical bodies** in the board's 3D assembly: enclosure shells, lids,
  front panels, screws and carrier boards from STEP files, copied into the
  project's `mechanical/` folder. Each body has a name, a kind, a position
  (z from the board's bottom face) and a rotation, can be hidden, made
  see-through (5–100 %) and left out of the check, and is cut by the
  section view. Every change is one undo step. See
  [Enclosure and mechanical check](docs/guide/enclosure.md).
- **Enclosure panel** in the 3D view (the box button): add STEP files, make
  a box, edit the selected body (position, rotation, opacity, kind, name),
  centre it on the board, remove it; clicking a solid body in 3D selects
  it. The view fits the enclosure when it first appears.
- **Make box:** a simple box enclosure that fits the board — the outline
  plus 0.5 mm inside, 2 mm walls, the board 4 mm above the floor on bosses
  under its mounting holes, the lid 2 mm above the tallest part — as two
  real STEP solids.
- **Enclosure check**, after every change while _Check while editing_ is on:
  - `mechanical-collision` (error): a part or the board cuts into a body or
    lies inside it;
  - `mechanical-clearance` (warning): closer than the new minimum
    **Clearance to the enclosure** of the design rules (0.5 mm); the board
    may rest on a body;
  - `mechanical-mounting` (warning): a boss without a mounting hole, a hole
    without a boss, a hole beside its boss or smaller than its screw hole;
  - `mechanical-opening` (warning): a connector reaching over the board
    edge with no opening in front of it;
  - `mechanical-height` (warning): a part taller than its height area.

  Findings are red and orange markers in 3D; a click moves the view there
  and selects the part. Parts without a 3D model are checked as boxes of
  their courtyard and their `Height` property (else 3 mm). The findings are
  part of the layout editor's design rules check, with translated messages,
  severities and accepted findings like every other check.

- **From the enclosure:** _Board outline_ replaces the board outline with
  the room inside the enclosure at the board plane, less the clearance;
  _Keep-out and height areas_ adds keep-out areas where the enclosure
  crosses the board and **height areas** for both sides. A height area is a
  keep-out area with a maximum part height (new _Limit the part height_ in
  the keep-out dialog, `maxHeight` in the file).
- **Assembly export:** _With the enclosure (shown bodies)_ in the 3D view's
  export menu, `ewerk export-3d --mechanical` and `board3d.export
{"mechanical": true}` write the board, its parts and the enclosure into
  one STEP, GLB or VRML file (exact solids in STEP).
- `ewerk mechanical list|add|move|remove|check|enclosure|section|outline|areas`
  ([CLI reference](docs/reference/cli.md#ewerk-mechanical)); `check` exits
  with 1 on collisions.
- Engine methods `mechanical.list`, `.add`, `.update`, `.remove`, `.check`,
  `.enclosure`, `.section`, `.outline`, `.areas`; findings of `pcb.drc` and
  `mechanical.check` carry a 3D `point`
  ([engine API](docs/reference/engine-api.md#enclosure)).
- MCP tools `list_mechanical`, `add_mechanical`, `edit_mechanical`,
  `check_enclosure`, `make_enclosure` and `board_from_enclosure` for AI
  agents.
- The engine reads STEP files with only flat faces itself, so the command
  line checks generated enclosures and package models without the app;
  curved files are tessellated by the app (and its engine host does that
  on its own before a check that needs them).
- [ADR-0018](docs/adr/0018-enclosure-check.md) records the decisions.

## [0.17.1] - 2026-11-21

Parts from datasheets: open a part's PDF datasheet and get its symbol, an
IPC-7351 footprint, a 3D STEP model and the component, after checking every
value next to the datasheet. Your own AI agent can help through MCP.

Version 0.17.0 was tagged but never published: its macOS build failed (see
**Fixed**). 0.17.1 is the same release.

### Added

- **Part generator:** _Create from a datasheet_ in the library editor,
  _Generate a part from a datasheet_ in the command palette, or a PDF dropped
  onto the window opens a dialog with the datasheet on the left (page by
  page, zoom) and four steps on the right. Every value read from the
  datasheet has a page button that turns to its page and frames the place it
  came from. See [Parts from datasheets](docs/guide/part-generator.md).
  - **Part:** name, manufacturer, part number and description from the PDF's
    title, author and pages; for family datasheets the file name chooses
    the part (`lm358.pdf`).
  - **Package:** every package found (SOIC, SSOP, TSSOP, MSOP, QFP, QFN,
    DFN, BGA, SOT-23, SC-70, SOT-223, SOT-89, DPAK, DIP, TO-220, TO-92,
    chips …) with family and pin count; the dimensions (JEDEC symbols, min,
    nom and max in millimetres) from the datasheet's dimension tables —
    millimetre or inch columns, TYP and BSC values, manufacturer letters
    matched by value — and standard values of the package for the rest,
    marked _standard_. The beginner mode shows the main dimensions, the
    advanced mode lets you change every value, the family and the exposed
    pad.
  - **Pins:** from pin tables with or without rules, over several pages,
    with one column of pad numbers per package; from two-row pinout drawings
    when there is no table. Pad numbers (also lists and ranges), names, types
    (from the type column or the name) and functions can be corrected, pins
    added and removed.
  - **Result:** previews of the symbol (pins by function: supply on top,
    ground at the bottom, inputs left, outputs right, groups together, units
    above 64 pins), the footprint and the 3D model, the library checks and
    notes; names, IPC density and unit size in the advanced mode. _Generate
    part_ adds symbol, footprint and component to a project library in one
    undo step and writes the model to `models/<footprint>.step`.
  - **Duplicate check:** a part of the project libraries or the base library
    with the part's name or part number **and** nearly the same pads (same
    numbers, centres within 0.15 mm) is named with its library; use it or
    make the new one anyway. The part in other packages is mentioned.
  - **Help from your AI agent:** save the draft (`parts/<name>.part.json`),
    copy a request for your agent, load the corrected draft. The app never
    talks to an AI service and stores no API key.
- **PDF reader** of its own: compressed and broken files, object streams,
  files protected against copying (RC4, AES-128, AES-256), simple and
  composite fonts, rotated pages; a 650-page datasheet reads in about 0.3 s.
- **Footprint wizard:** new families _Small outline transistor_ (SOT-23 with
  3, 5, 6 or 8 leads, SC-70), _Leads and a tab_ (SOT-223, SOT-89, TO-252,
  TO-263 with the cut middle lead), _Dual in-line_ (DIP) and _Leads in a row_
  (TO-92, TO-220), with presets; gull-wing packages can have an exposed pad.
  See [Footprint wizard](docs/guide/footprint-wizard.md).
- **3D models of packages** as exact solids (STEP): bodies, gull-wing leads,
  terminals, balls, pins, tabs and exposed pads with a pin-1 mark.
- **Engine methods** `datasheet.read`, `datasheet.page`, `datasheet.text`,
  `datasheet.extract`, `part.preview`, `part.duplicates`, `part.generate`,
  `part.draftSave`, `part.draftLoad`. See the
  [engine API](docs/reference/engine-api.md#datasheets-and-parts).
- **MCP tools** `datasheet_info`, `datasheet_text`, `datasheet_extract`,
  `part_draft_read`, `part_draft_write`, `part_preview`, `part_generate`.
- **Command line:** `ewerk part text | extract | generate`;
  `ewerk synth datasheets` writes two synthetic datasheets to try the
  generator. See the [command-line reference](docs/reference/cli.md#ewerk-part).

### Changed

- Pad numbers in footprint previews are at most 1.2 mm high, so large
  exposed pads keep a readable number.

### Fixed

- The macOS build of 0.17.0 failed: the PDF viewer's library was packed into
  the app with a native module it does not need there (the viewer draws in
  the window), which the universal macOS build refused. The library is now
  bundled with the rest of the interface only.

### Notes

- Scanned datasheet pages have no text to read (no OCR); four-sided pinout
  drawings are not read. Enter such values by hand or let your AI agent
  read them. See ADR-0017.

## [0.16.0] - 2026-11-16

Advanced layout: push-and-shove routing, blind, buried and microvias,
controlled impedance with a beginner and an advanced working mode,
differential pairs, length matching with meanders, teardrops, stitching
vias, channels for repeated sheets and assembly variants.

### Added

- **Blind, buried and microvias:** two switches in the design rules (_Allow
  blind and buried vias_, _Allow microvias_), microvia minimums and microvia
  sizes per net class; a **Via type** in the layout toolbar chooses the via
  a layer change places while routing (through, blind / buried between the
  two layers, or a microvia between neighbouring layers); the properties
  panel shows and changes the first and last layer and the microvia mark.
  The DRC checks the new types (`via-type`, `via-layers`) and measures
  microvias against their own minimums; custom rules see `A.viaType`. The
  3D view and the STEP export end blind and buried holes inside the board;
  the DSN file offers the allowed vias to autorouters and sessions bring
  them back (`uVia…` for microvias); the KiCad export writes `blind` and
  `micro` vias and the rule switches. New engine method `pcb.viaFits`;
  `pcb.routeStart` returns the microvia sizes and the allowed via types. See
  [Blind, buried and microvias](https://ujap1994.github.io/ElectronicWerk/guide/vias).

- **Push and shove:** a **Router** choice in the layout toolbar: _Walk
  around_ (the default) or _Push and shove_. In push-and-shove mode a new
  track takes the direct way and pushes the tracks of other nets aside
  (they may push further tracks); the pushed tracks follow the clearance
  outline of the new track with 45° bends only and are drawn while you
  route. Pads, vias, locked and curved tracks, keep-outs and the board edge
  stay; when the tracks cannot make room, the route walks around. The route
  and the pushed tracks are one undo step. Engine: `pcb.route` and
  `pcb.addTracks` take `"mode": "shove"`. See
  [Push and shove](https://ujap1994.github.io/ElectronicWerk/guide/routing#push-and-shove).

- **Controlled impedance:** an **Impedance** tab in the design rules
  computes track widths and pair gaps for a target impedance from the
  stack-up (microstrip on outer layers, stripline on inner layers,
  edge-coupled differential pairs; Hammerstad–Jensen, Wheeler and IPC-2141).
  Net classes follow **impedance profiles** (target and tolerance); the
  router routes their nets with the profile's width on each layer and
  changes the width with the layer, and a new DRC check `impedance`
  (warning) reports tracks outside the tolerance. In the **beginner**
  working mode you only pick the interface of a class (USB 2.0, USB 3,
  Ethernet, HDMI, LVDS/MIPI, PCI Express, CAN/RS-485, 50 Ω RF) and the sizes
  are computed and applied; in the **advanced** mode you edit the profiles,
  set widths and gaps per layer by hand and use a calculator. New engine
  methods `pcb.impedance` and `pcb.impedanceCalc`; `pcb.routeStart` returns
  the profile's sizes and `layerWidths`, and `pcb.addTracks` takes a width
  per segment. See
  [Controlled impedance](https://ujap1994.github.io/ElectronicWerk/guide/impedance).
- **Differential pairs:** a **Route differential pair** tool (key **6**)
  routes both nets of a pair together: pairs are found by their net names
  (`USB_DP`/`USB_DN`, `D+`/`D-`, `TX_P`/`TX_N`, `CANH`/`CANL`), the router
  finds a way for both tracks as one, both leave their pads straight and
  join at 45°, keep the gap of their class (or impedance profile) around
  every bend, and end on the pads of the pair at the target. Both tracks
  are one undo step. A new DRC check `pair-gap` (warning) measures the gap
  of coupled tracks for classes with a differential impedance profile.
  New engine methods `pcb.routePair` and `pcb.pairs` (pairs with the length
  of each net and the skew); `pcb.routeStart` finds the partner with
  `"pair": true` and `pcb.addTracks` takes the partner's tracks. See
  [Differential pairs](https://ujap1994.github.io/ElectronicWerk/guide/routing#differential-pairs).
- **Length matching:** a **Lengths** tab in the design rules sets the
  largest skew of the differential pairs per net class (the beginner mode
  sets the usual value of the interface: 1.25 mm for USB 2.0 and Ethernet,
  0.125 mm for USB 3, HDMI, LVDS/MIPI and PCI Express) and **length groups**
  (nets by name pattern that must match within a tolerance). The new
  **Lengths** dialog lists the pairs and groups with their lengths and
  status; **Match lengths** makes every net that breaks a rule long enough
  with meanders (45° corners, exact length, the side with room, clearances
  kept, one undo step). In the advanced mode the meander shape can be set
  and a selected track tuned to a length of its own. New DRC checks
  `pair-skew` and `length-match` (warnings); new engine methods
  `pcb.lengths`, `pcb.tuneLength` and `pcb.matchLengths`. See
  [Length matching](https://ujap1994.github.io/ElectronicWerk/guide/lengths).
- **Teardrops:** a **Teardrops** button in the layout tool bar adds a
  teardrop at every end of a straight track in a pad or via of its net (or
  removes them all), each a filled copper zone of the highest priority that
  keeps the clearance to other nets. In the advanced mode their shape can be
  set (pads and/or vias, length and width in % of the pad size, longest and
  widest, curved or straight sides); it is kept in the design rules. KiCad
  export and import keep teardrop zones as teardrops. New engine method
  `pcb.teardrops`. See
  [Teardrops](https://ujap1994.github.io/ElectronicWerk/guide/teardrops).
- **Stitching vias and via fences:** a **Stitching vias** button fills a
  copper zone with a grid of vias of its net (where another layer has
  copper of the net too) or puts a via fence of a net along both sides of
  the selected tracks; vias keep every clearance, hole distance and the
  board edge, stay off their own net's copper and out of keep-outs, and the
  zones are filled again. **Remove vias** removes the free vias of the net
  there. Pitch, staggered rows, gap and via size in the advanced mode. New
  engine method `pcb.stitch`. See
  [Stitching vias](https://ujap1994.github.io/ElectronicWerk/guide/stitching).
- **Channels:** a sheet used more than once gives one group of parts per
  use. The new **Channels** dialog copies the layout of one channel to the
  others: placement (moved by the offset between the channels) and, if
  wanted, the tracks and vias with each channel's nets, as one undo step.
  New engine methods `pcb.channels` and `pcb.copyChannel`; `ewerk synth
channels` makes a small example. See
  [Channels](https://ujap1994.github.io/ElectronicWerk/guide/channels).
- **Assembly variants:** variants in the project overview list the parts
  that differ from the design (fitted, not fitted, another value). Output
  jobs are made for a variant (bill of materials, pick-and-place, solder
  paste, IPC-2581, documentation, 3D model; `${VARIANT}` holds its name).
  `project.setProperties` takes `variants`, `outputs.bom` a `variant`. See
  [Assembly variants](https://ujap1994.github.io/ElectronicWerk/guide/variants).
- **Working mode** setting: _Beginner_ (default) or _Advanced_ decides how
  much ElectronicWerk computes and applies for you. See
  [Settings](https://ujap1994.github.io/ElectronicWerk/guide/settings#working-mode).

### Changed

- **Dragging a track keeps 45° routing:** the tracks attached to a dragged
  segment keep their directions and slide along their own lines; ends at
  pads, vias or branches get a short 45° joiner. The result is drawn while
  you drag (new engine method `pcb.editPreview`). Before, the neighbours
  were stretched to any angle.
- The router no longer treats zone fills of other nets as obstacles: tracks
  and vias may cross a filled zone, which keeps its clearance again when it
  is filled the next time (as in KiCad).
- Rules dialog: wider, with the new **Impedance** and **Lengths** tabs.
- Development builds use less disk space (line tables only).

## [0.15.1] - 2026-11-15

### Fixed

- **External autorouters:** the DSN file marked the board's unlocked tracks
  and vias as `(type route)`, which Freerouting reads as fixed: it routed
  around them instead of improving or repairing them. Unlocked routing now
  has no type, as in KiCad's DSN files; locked routing stays `protect`.
- **Session import:** wires and vias that the router writes as protected
  were dropped, so a net whose existing tracks Freerouting kept lost them on
  import. They now come in, unless they are the board's own locked tracks
  and vias.
- The help of `ewerk import` and `ewerk import library` names Eagle projects
  and `.lbr` libraries.

### Changed

- The external autorouter is tested with **Freerouting 2.5.0**: a recorded
  Freerouting run on the Eagle test board is replayed in every build (no
  unrouted connection and no design rule error after the import);
  `scripts/record-freerouting.sh` records it again. The guide describes how
  to run Freerouting without its window and with its usage statistics off.
- The Eagle test board has no shorts any more (a header pad and a track that
  crossed a capacitor pad), and its tracks bend at 45°.

## [0.15.0] - 2026-11-15

Interoperability: Eagle projects come in, every project goes out as a
KiCad project, boards travel to external autorouters and back, Gerber files
become a reference drawing and the outline goes to mechanical CAD as DXF.

### Added

- **Eagle import** of schematics (`.sch`), boards (`.brd`) and libraries
  (`.lbr`) in Eagle's XML format (Eagle 6 to 9): parts and gates, one
  symbol per device with pins numbered by its pads, packages with SMD pads,
  through-hole pads (round, square, octagon, long, offset) and holes,
  sheets (a top sheet holds several), nets kept exactly (labels on their
  wires, global net names), supply symbols as power symbols, elements
  (mirrored ones on the bottom), tracks, arcs, vias, pours, mounting holes,
  net classes and design rule minimums; the board is linked to the
  schematic. "Import Eagle project" on the start screen, in the File menu
  and the command palette; `ewerk import eagle`; `.lbr` files in the
  library import. See
  [Importing Eagle projects](https://ujap1994.github.io/ElectronicWerk/guide/import-eagle).
- **KiCad export** of a whole project in the KiCad 8 format (opened by KiCad
  8, 9 and 10): `.kicad_pro` with net classes, patterns, board minimums and
  text variables; one `.kicad_sch` per sheet with embedded symbols and
  instance paths; power ports as power symbols; the `.kicad_pcb` with
  stack-up, footprints, tracks, vias, zones and drawings, linked to the
  schematic; the project's own symbols and footprints with library tables;
  a note of what KiCad cannot hold. File menu and command palette ("Export
  as KiCad Project…"), `ewerk project export-kicad`, engine method
  `project.exportKicad`. See
  [Exporting to KiCad](https://ujap1994.github.io/ElectronicWerk/guide/export-kicad).
- **External autorouters (Specctra):** the board as a DSN file (layers,
  outline, keep-outs, pours, parts with their pads, nets with net classes
  and vias, locked routing protected) and the router's session (SES) back:
  its routing replaces the unlocked tracks and vias of the routed nets in
  one undo step. Autorouter dialog in the layout editor, `ewerk board
export-dsn` / `import-ses`, engine methods `pcb.exportSpecctra` and
  `pcb.importSession`. See
  [External autorouters](https://ujap1994.github.io/ElectronicWerk/guide/autorouter).
- **Gerber and drill files as a reference drawing:** filled areas on user or
  mechanical layers (dark shapes united, clear shapes cut out) for tracing a
  board from its manufacturing files or comparing a design with them;
  dialog in the layout editor, engine methods `pcb.gerberPreview` and
  `pcb.importGerbers`. See
  [Gerber files as a reference](https://ujap1994.github.io/ElectronicWerk/guide/gerber-reference).
- **DXF output** of the board outline and the mechanical and user layers
  (ASCII DXF R12, millimetres or inches, one file or one per layer,
  relative to the drill and placement origin; with a panel, the whole
  panel). See
  [DXF drawings](https://ujap1994.github.io/ElectronicWerk/guide/dxf-export).

### Fixed

- DXF drawings were imported mirrored vertically: an asymmetric board
  outline came in upside down, and "move the lower left corner to the
  origin" put the drawing below the origin.

## [0.14.1] - 2026-11-15

The GitHub integration is switched off while its sign-in is reviewed, and
the sign-in is rebuilt to ask GitHub for as little as possible.

### Changed

- **The GitHub integration is switched off.** ElectronicWerk offers only
  projects on this computer: **Open from GitHub**, **Sign in to GitHub**,
  the storage choice of the new project wizard, **Source control** in the
  project tree and toolbar and the GitHub section of the settings are
  hidden, and the main process registers no GitHub handler at all. Start
  ElectronicWerk with `EW_ENABLE_GITHUB=1` to try it. The update check and
  the base library download are not affected. See
  [GitHub and source control](https://ujap1994.github.io/ElectronicWerk/guide/github).
- **The browser sign-in uses a GitHub App instead of an OAuth app.** It may
  only read and write the contents of the repositories the user chooses for
  it on GitHub (**Choose repositories…**), cannot create or delete
  repositories, and its tokens expire after 8 hours; ElectronicWerk renews
  them shortly before with the refresh token (valid for 6 months), one
  renewal at a time, and signs out when GitHub ends the sign-in. No client
  secret is shipped. Signed in with the app, projects go into an empty
  repository created on GitHub (**New repository on GitHub…** opens GitHub's
  page with the name filled in), and the repository lists show exactly the
  repositories the app may use.
- **Create a token on GitHub** opens the page for a fine-grained token,
  filled in with the permission _Contents: Read and write_ and 90 days of
  validity, instead of a classic token with the `repo` scope.
- The stored sign-in keeps the token's expiry and refresh token (encrypted
  as before); tokens stored by 0.12 to 0.14 keep working.

## [0.14.0] - 2026-11-15

The assembly assistant and extras: solder boards by hand step by step,
make panels for the board maker, count the design and write its
documentation in one HTML file.

### Added

- **Assembly assistant** for a board: the parts in groups (side, mounting,
  value, footprint), SMD before through-hole, small parts first (or by value,
  count or designator); the current parts highlighted and later ones dimmed;
  checklist with Space and arrow keys; finished boards counted; workbench
  mode and its own window with full screen. The progress is saved at once in
  `assembly.json`. `ewerk assembly` prints the checklist; engine methods
  `assembly.plan`, `assembly.mark`, `assembly.reset`. See
  [The assembly assistant](https://ujap1994.github.io/ElectronicWerk/guide/assembly).
- **Panels** in output jobs: columns and rows, mouse bites or V-score, rails,
  tabs, fiducials and tooling holes, with a live preview and translated
  hints. Gerber, drill, drill map and pick and place are made for the panel;
  V-score lines go to their own Gerber file. Engine method
  `outputs.panelPreview`. See
  [Panels](https://ujap1994.github.io/ElectronicWerk/guide/panels).
- **Design statistics** in the project details, `ewerk project stats` and
  `project.statistics`: schematic, BOM and per board size, pads, holes, vias,
  track length, smallest sizes and routing completion.
- **Project documentation** output: one self-contained HTML file with the
  sheets, board views, assembly drawings, stack-up, BOM, holes and
  statistics. See
  [Project documentation](https://ujap1994.github.io/ElectronicWerk/guide/documentation).

### Fixed

- Schematic prints (PDF, SVG) resolve `${SHEET_NAME}` per sheet.
- The output list of the output job editor keeps its move and remove
  buttons visible next to a long **Add output** list.
- Links to sections in a few documentation pages pointed nowhere.
- The demo project keeps every part inside the board outline, and its pin
  headers are through-hole parts.

## [0.13.0] - 2026-11-14

Scripts and AI agents: boards can be designed without the window — from a
terminal, in CI pipelines and by AI agents over the Model Context Protocol —
with designators, pin names and millimetres, from the first part to the
routed board and the Gerber files.

### Added

- **Design methods** in the engine (`design.*`): place parts (from the
  project or the base library, footprints also from the footprint wizard
  presets such as `0805` or `SOIC-8`), change them, connect pins by number or
  name (`R1.2`, `U1.VCC`) with net labels or power ports, mark pins as
  unconnected, list parts and nets, update the board, place and arrange
  footprints and route the unrouted connections (walkaround router, 45°
  bends). Every call is one undo step. See
  [Scripts and AI agents](https://ujap1994.github.io/ElectronicWerk/guide/automation).
- **`ewerk schematic`** (`list`, `nets`, `place`, `set`, `connect`,
  `no-connect`, `annotate`, `erc`, `netlist`) and **`ewerk board`** (`info`,
  `update`, `place`, `arrange`, `route`, `fill-zones`, `drc`), with `--json`.
- **`ewerk script`**: engine calls from a JSON or JSON Lines file in one
  session, with `--project`, `--keep-going`, `--dry-run` and `--json`.
- **`ewerk mcp`**: an MCP server for AI agents (Claude Desktop, Claude Code,
  VS Code, Cursor, …) with 26 tools from opening a project to generating the
  manufacturing files; changes are saved after every tool call.
- **JSON-RPC 2.0** in `ewerk rpc`: numeric error codes with the engine's code
  in `data`, notifications and batches; the short form still works.
- `ewerk methods --json`: every engine method with a summary.
- **AI agents and scripts** in the settings: the MCP configuration to copy,
  the download of `ewerk` and the guide.
- The **scripting cookbook** (shell, scripts, Python, Node.js, GitHub
  Actions, batch jobs, jq) with examples that run as tests.
- History labels of board edits in the undo menu (update board, place,
  route, fill zones) are translated.

### Changed

- **Exit codes** of `ewerk`: `1` now only means that a check found errors
  (validation, ERC, DRC, failed outputs, script steps); a command that could
  not run (unknown part, missing project, invalid JSON) exits with `3`.
- Saving refuses to overwrite files that another program (an AI agent, the
  command line, another window) changed since the project was opened (new
  error code `changedOnDisk`); the app explains how to keep both.

## [0.12.0] - 2026-11-14

GitHub and source control: projects go to GitHub from the new-project
wizard, and the new **Source control** view commits, pushes and pulls them,
switches branches and shows the history. Projects open from GitHub on any
computer. Git runs inside ElectronicWerk, so no git installation is needed.

### Added

- **Sign-in to GitHub** in the settings (and wherever it is needed): with the
  browser through GitHub's device flow (a code confirmed on github.com, no
  password in the app; offered once ElectronicWerk's GitHub app is
  configured) or with a personal access token, checked with GitHub before it
  is kept. The token is encrypted with the system keychain (macOS Keychain,
  Windows DPAPI, Linux Secret Service), with a warning when Linux has no
  keyring, and is sent to GitHub only. See
  [GitHub and source control](https://ujap1994.github.io/ElectronicWerk/guide/github).
- **On GitHub** in the new-project wizard: a new repository (name, description,
  private by default) or an existing empty one. ElectronicWerk creates the
  project, a README, the first commit and the repository, and pushes.
- **Source control** view (at the end of the project tree and in the
  toolbar, with the number of changed files): the repository with **Open on
  GitHub**, the branch and how it compares with GitHub, the changed files
  (new, changed, deleted; all or chosen files are committed), the commit
  message, **Commit**, **Commit and push**, **Check GitHub**, **Pull**,
  **Push** and the history.
- **Pull** fast-forwards, or creates a merge commit when both sides changed
  different files. A file changed here and on GitHub is reported as a
  conflict and nothing changes; ElectronicWerk never merges inside a file.
  After a pull the project is read again.
- **Branches**: switch to a local branch or a branch that exists only on
  GitHub, and create new branches.
- **Put the project on GitHub** for projects created on this computer.
- **Open from GitHub** on the start screen: a filtered list of the account's
  repositories, cloned into a folder of choice and opened.
- Commands **Open from GitHub**, **Sign in to GitHub** and **Source control**
  in the command palette.

### Changed

- Buttons with an icon keep a small gap between icon and label.

## [0.11.0] - 2026-11-13

The online part libraries: parts from **SnapEDA** and **Ultra Librarian**,
the two largest online part libraries, come into the project with their
symbol, footprint and 3D model, checked against the base library. As both
providers' terms require, ElectronicWerk does not search or download on
their websites by itself: the user does, in an isolated provider window or
in their own browser, and ElectronicWerk imports the downloads.

### Added

- **Online part libraries** dialog (**Find parts online** in the command
  palette, **Online parts** in the library manager, **Search online…** in
  the symbol chooser): a part number or keyword opens SnapEDA's or Ultra
  Librarian's search page, in a provider window or in the user's own
  browser. See
  [Online part libraries](https://ujap1994.github.io/ElectronicWerk/guide/online-parts).
- **Provider windows**: each provider in a separate, isolated browser with
  its own persistent profile (the sign-in stays there; ElectronicWerk never
  sees passwords), sandboxed, without access to the app, https only, sign-in
  pop-ups in the same profile. Files downloaded there are offered for
  import at once; other files (datasheets) are saved and the folder named.
- **Import of part downloads** (KiCad ZIPs of SnapEDA, Ultra Librarian or any
  other source, or single `.kicad_sym`, `.kicad_mod` and STEP files): a
  dialog shows the symbols, footprints and 3D models with their pins and
  pads, what the project library has already, and problems (for example a
  KiCad 5-only download). The library name (prefix of the imported names)
  and the target library can be chosen. The import is one undo step; the 3D
  models are copied into `3d/<library name>/` in the project folder and the
  footprints point at them with `${KIPRJMOD}`, so the 3D view and the 3D
  exports find them.
- **Duplicate check against the base library**: every downloaded footprint
  and symbol is compared with the base library (identical, the same pads,
  pads within 0.05 mm; symbols with the same drawing or pins). A footprint
  the base library has can be replaced by the library's (preselected for
  identical ones); the downloaded symbol then uses it.
- **Accounts** in the settings: sign in, sign out (deletes the provider
  window's sign-in and stored data) and the terms of use of each provider.
- `ewerk import archive <file> --project <project> [--use-library]
[--dry-run]` imports a download on the command line; engine methods
  `import.archivePreview` and `import.archive`.

### Changed

- The roadmap's milestone M10 covers SnapEDA and Ultra Librarian only, as
  decided by the maintainer; distributor APIs (Octopart, Digi-Key, Mouser,
  LCSC) are not planned.

### Security

- A download may not unpack outside its folder, have more than 2,000
  entries or unpack to more than 512 MB.

### Tests

- Synthetic downloads laid out like SnapEDA's and Ultra Librarian's
  (`scripts/make-parts-fixture.py`): preview, duplicate check against a
  test base library, import with models, undo and archives with paths
  outside their folder.
- End-to-end tests against a local stand-in website: search opens the
  provider window (without the app's API), a download there is imported,
  a download from the own browser too, and the settings list the accounts.

## [0.10.0] - 2026-11-13

The 3D release: every board can now be looked at in 3D while it is edited —
in a tab or in its own window on a second monitor — and handed to
mechanical CAD as a STEP assembly. The parts' placement is verified against
KiCad 10 and the STEP export is read back with OpenCASCADE in every CI run.

### Added

- **3D view** of every board (the cube in the layout editor's toolbar,
  **3D view** in the board's details, **Show the 3D view** in the command
  palette): the laminate with its holes and cut-outs, the outer copper in
  the colour of the surface finish (gold for ENIG, bright copper for OSP,
  silver for HASL), the transparent solder mask and the silkscreen in the
  stack-up's colours, the solder paste, the plated walls of holes and the
  3D models of the parts. The heights come from the stack-up; parts stand on
  the outer copper of their side. See
  [The 3D view](https://ujap1994.github.io/ElectronicWerk/guide/view-3d).
- **Live updates:** the 3D view follows every edit of its board, undo and
  redo included. Moved, turned and flipped parts are placed again at once
  (about 7 ms for a board with 5,000 parts); the copper, mask and
  silkscreen follow as soon as the edits pause.
- **3D view in its own window** for a second monitor; it closes with the
  project or the main window.
- **Shared selection** between the layout editor, the schematic and the 3D
  view, in every window: a part clicked in 3D is selected in the layout
  editor (and its symbol, with cross-probing on), a part selected in the
  layout is framed in 3D. Shift-, Ctrl- or ⌘-click adds parts.
- **Camera:** isometric view, top, bottom, front, back, left and right,
  fit (**Home**), perspective or orthographic projection, turning, panning
  and zooming towards the pointer.
- **Show** switches for the parts of each side, parts marked “do not
  populate”, silkscreen, solder mask, copper, solder paste, the board and
  the inner copper layers (remembered for all boards).
- **Sections** along x, along y or horizontal, with a position slider and
  the choice of the side to keep; cut solids show their inside.
- **Measuring** between two points on any surface, with the distance and
  its x, y and z parts.
- **Screenshots** of the 3D view as PNG images.
- **3D models of the parts** are found like KiCad finds them: `${KIPRJMOD}`
  and relative paths in the project folder, environment variables, KiCad's
  model variables also in the 3D folders of KiCad installations (macOS,
  Windows, Linux, Flatpak), `.step` files for `.wrl` paths, then the base
  library (downloading its mesh pack the first time). STEP files are
  converted with OpenCASCADE once and cached. The status line counts the
  loaded models and lists the ones that were not found.
- **STEP export** of the board assembly (AP214) for mechanical CAD: the
  board as an exact solid (outline lines and arcs, holes as true cylinders,
  cut-outs; polygons if holes overlap), every part as an instance of its
  model's original STEP file (written once per model), mesh-only models
  (from the downloaded library) as faceted surfaces with their colours.
  See [3D models: STEP, GLB and VRML](https://ujap1994.github.io/ElectronicWerk/guide/export-3d).
- **GLB** (binary glTF 2.0) and **VRML 2.0** exports with the board's
  materials and one shared mesh per model.
- The exports run from the 3D view (**Export**), as a **3D model** output in
  output jobs (format, origin — drill and placement origin, board centre or
  board coordinates —, VRML units, parts not placed; missing models are
  reported in the results) and on the command line with
  `ewerk export-3d <project> [--format step|glb|vrml] [-o <file>]`.
- Engine methods `board3d.scene` (the board meshes as a binary buffer with
  the parts and the found models), `board3d.parts` (placements only, for
  live updates), `board3d.resolve` and `board3d.export`.

### Changed

- The footprint editor's **3D preview** looks models up like the 3D view: a
  STEP file in the project folder or a KiCad installation is shown too, not
  only base library models.
- **KiCad import:** the 3D models of bottom-side footprints get the same half
  turn as their pads, so they sit on their pads (they were turned by 180°
  before). Projects imported earlier keep the old model rotation until they
  are imported again.
- The layout editor always shares its selection with the 3D view; the
  schematic still follows it only with cross-probing on.
- Tessellated STEP files are cached by their content (`step-<hash>.glb`), so
  a changed file is converted again and the exports find the meshes.
- The STEP output kind of output jobs, skipped until now, is the new
  **3D model (STEP, GLB, VRML)** output (`3d/<board>.step` by default).

### Tests

- The placement of every part of the blinky fixture (positions, rotations,
  the bottom side) is compared with KiCad 10's export of the same board
  (`scripts/make-kicad-3d-reference.py`).
- The STEP assembly of the blinky fixture is a reference file; a vitest reads
  it back with OpenCASCADE and checks the board body, its size and origin
  and every part. Locally, with KiCad's own models, the exported parts match
  `kicad-cli pcb export step` triangle for triangle.
- The board body's volume (laminate minus holes), tiled triangulation, GLB
  round trips, VRML transforms and the Part 21 reader are unit-tested.
- Performance budgets in CI: the 3D board of the M board below 1 s, of the L
  board below 5 s, the placements of the L board below 50 ms.
- End-to-end tests open the 3D view from the layout editor, the details and
  the command palette, switch views, projection, layers and sections,
  measure, export STEP, save a screenshot, open the 3D window and check that
  it follows a part turned in the layout editor and shares the selection.

## [0.9.0] - 2026-11-13

The manufacturing release: a board designed in ElectronicWerk can now be
ordered. **Output jobs** generate Gerber X2 and Excellon files, a drill map,
the bill of materials, pick-and-place files, IPC-D-356 and IPC-2581
netlists, PDF and SVG prints and a ZIP package in one click, with presets
for common board makers, and a built-in **Gerber viewer** shows the files as
a board maker reads them. The Gerber and drill output is verified against
KiCad 10 in every CI run.

### Added

- **Output job editor**: output jobs (`outputs/*.ewout`) open in a tab of
  their own from the new **Outputs** button of the project toolbar, the
  project tree or the command palette. The list on the left holds the
  outputs in the order they run, each with a switch and the badge of its
  last result; the settings on the right edit the selected output (name,
  subfolder and every option of its kind); **Add output**, the arrows and
  the bin add, move and remove outputs. Every change is one undo step. See
  [Output jobs](https://ujap1994.github.io/ElectronicWerk/guide/outputs).
- **Generate all** writes every enabled output into the job's output folder
  (`outputs/generated` by default) and lists the results — generated,
  skipped or failed with the reason — with every file; **Open** opens a file
  with its application, the arrow shows it in the file manager.
  **Generate this output** runs a single output. Paths that leave the
  project folder are rejected.
- **Gerber X2** files for every fabrication layer (copper, solder mask,
  paste, silkscreen, board outline): millimetres with six decimals, so
  coordinates are written exactly; standard apertures for circles,
  rectangles and ovals and parameterless aperture macros for every other
  pad shape (rounded and chamfered rectangles, trapezoids, custom pads);
  zone fills as regions with their holes; texts in ElectronicWerk's stroke
  font. **X2 attributes**: file function and polarity, generation software,
  project id, aperture functions (`SMDPad`, `ComponentPad`, `ViaPad`,
  `Conductor`, …) and the net, pin and component of every object. A
  **Gerber job file** (`.gbrjob`) lists the layers, the stack-up and the
  board size. Attributes and the job file can be switched off, and Protel
  file extensions (`.gtl`, `.gbs`, …) chosen, for older CAM systems. Options
  for tented vias, paste for parts that are not placed and values and
  designators on the silkscreen. See
  [Gerber and drill files](https://ujap1994.github.io/ElectronicWerk/guide/gerber-drill).
- **Excellon drill files** in metric decimal format with file and tool
  functions: plated and non-plated holes in separate files or one file,
  blind and buried vias in one file per layer pair, slots as `G85`.
- **Drill map** as PDF or SVG: the board outline and every hole drawn with
  a symbol per drill size, with a legend of the drills (size, count, plated
  or non-plated, slots).
- **Bill of materials** as CSV (UTF-8 with byte order mark, comma,
  semicolon or tab), **Excel workbook** (bold frozen header, filter, fitted
  columns) or **HTML page** (light and dark, prints well): configurable
  columns (item, quantity, designators, value, footprint, symbol,
  description, side, mounting, DNP and any symbol field such as
  `Manufacturer`, `MPN` or `LCSC`) with their own headings, grouping by any
  fields, designators in natural order and an optional list of parts that
  are not placed. The settings show a **live preview** of the first 50
  lines. See [Bill of materials and pick and place](https://ujap1994.github.io/ElectronicWerk/guide/bom-placement).
- **Pick-and-place files** (CPL) with generic, JLCPCB or KiCad columns, in
  millimetres or inches, relative to the board origin or the design origin,
  in one file or one per side, optionally with mirrored x on the bottom;
  footprints marked _Exclude from placement files_ are left out.
- **IPC-D-356** netlist for the electrical test of the bare board (pads,
  vias and their access sides, tented vias), matching KiCad's record by
  record on the test project.
- **IPC-2581** (revision C subset): content, logistic header, bill of
  materials, stack-up, layers, profile, packages, components, nets and the
  features of every layer in one XML file.
- **PDF and SVG prints** of the schematic (every sheet in hierarchy order,
  as the viewer draws it, with frame and title block), of chosen **board
  layers** (on one page or one page per layer, optionally seen from the
  bottom) and **assembly drawings** (one page per side with the outline,
  pads, part outlines and fitted designators, optionally with values), in
  colour or black and white, on paper of the drawing's size (1:1), A4, A3
  or Letter. PDFs have a bookmark per page, and their texts can be searched
  and copied. See [Prints and drawings](https://ujap1994.github.io/ElectronicWerk/guide/prints).
- **ZIP packages** of the files of chosen outputs for upload
  (`{board}-fabrication.zip`).
- **Presets** for board makers — Generic, JLCPCB, PCBWay, AISLER,
  Eurocircuits and OSH Park — that replace the outputs of a job in one
  undoable step (**Apply a preset…**). New projects and new output jobs
  start with the Generic preset. See [Ordering boards](https://ujap1994.github.io/ElectronicWerk/guide/ordering).
- **Gerber viewer**: opens the files of a job (**Gerber viewer** in the
  toolbar of the job) or any Gerber and drill files (**Gerber viewer: open
  Gerber and drill files…** in the command palette) in a read-only tab with
  the navigation, layer panel and **view from the bottom** of the 2D view.
  It reads RS-274X with or without X2 attributes (standard apertures, macros
  with expressions, arcs, regions, polarity, step and repeat) and Excellon
  (metric and inch, decimal and implicit coordinates, slots); layers are
  coloured by file function or extension, and problems are listed in the
  side panel. See [The Gerber viewer](https://ujap1994.github.io/ElectronicWerk/guide/gerber-viewer).
- **Stroke font**: an original monospace stroke font with the metrics of the
  viewer's font, covering ASCII, German letters and common electronics
  symbols (`µ`, `Ω`, `°`, `±`, `²`, …), for silkscreen texts and prints.
- **Command line**: `ewerk outputs run <project> [--job NAME] [--output
NAME …] [--json]` runs an output job, `ewerk outputs list` lists the jobs
  of a project and `ewerk outputs presets` the presets. See
  [Command-line tool](https://ujap1994.github.io/ElectronicWerk/reference/cli#outputs).
- **Engine API**: `outputs.presets`, `outputs.create`, `outputs.applyPreset`,
  `outputs.run`, `outputs.bom`, `outputs.files` and `gerber.scene`. See
  [Engine API](https://ujap1994.github.io/ElectronicWerk/reference/engine-api#output-jobs).
- New crate `ew-output` with every file format, a Gerber and Excellon
  reader and a rasterizer; a recording mode of the scene builder that keeps
  the vector drawing for prints. See
  [ADR-0009](https://github.com/Ujap1994/ElectronicWerk/blob/main/docs/adr/0009-manufacturing-outputs.md).

### Changed

- The fabrication job of new projects now holds the generic preset: Gerber
  X2, drill files, drill map, bill of materials (XLSX), pick and place,
  IPC-D-356, schematic PDF, assembly drawing and a ZIP package. Projects
  without a board get a schematic PDF and a bill of materials. The planned
  STEP output was removed from new jobs; existing STEP outputs are skipped
  until the 3D export arrives.
- Output jobs open from their details (**Open**) and with a double-click in
  the project tree, like sheets and boards; the notice about version 0.9 is
  gone.
- The demo project and the synthetic test boards route with 45° corners
  (straight and diagonal pieces) instead of right angles, like routes drawn
  in the layout editor; the Blinky test board chamfers its supply track.
  The documentation screenshots show no right-angled tracks.
- The KiCad import report suggests writing custom rules from `.kicad_dru`
  again as custom rules, instead of the old notice that the rule editor is
  still to come.

### Tests

- Gerber and drill files of the Blinky test project are compared pixel by
  pixel (20 µm) with the files KiCad 10 writes for the same board: copper,
  solder mask, paste, outline and drill files are identical apart from 2
  pixels of arc approximation. Every pad kind, shape and rotation is
  written, read back and compared with the model's geometry.
- The IPC-D-356 netlist is compared with KiCad's; every preset runs on the
  test project; the engine writes a job into a project folder; end-to-end
  tests generate the outputs of the demo project, check the BOM preview and
  apply a preset with undo.
- The performance budget of the full design rules check of the L board is
  5 s (half the 10 s of the requirement) instead of 3 s, measured as the
  best of two runs after a warm-up: shared CI runners took between 2.1 s and
  3.5 s for the same code, so the old budget failed at random.

## [0.8.0] - 2026-11-12

The layout release: boards are edited in ElectronicWerk itself. Tracks are
routed interactively around obstacles, copper zones fill with thermal
reliefs, the design rules (net classes, board minimums and custom rules in
a small query language) are checked online while you edit, and schematic
and board stay in sync in both directions.

### Added

- **Layout editor**: the board view becomes an editor with a tool column
  (select, place footprint, route, via, copper zone, keep-out area, board
  outline, text, highlight net), an **active copper layer** selector (Page
  Up / Page Down), turning (R), flipping to the other side (Shift+F),
  locking (L), aligning and distributing footprints, moving (M) and deleting,
  each as one undo step. Clicking a pad keeps the pad in the inspector while
  a drag moves its footprint. See [The layout editor](https://ujap1994.github.io/ElectronicWerk/guide/layout-editor).
- **Inspector editing** of board objects: designator, value, rotation, side
  and lock of footprints, width and layer of tracks, diameter and drill of
  vias, the text of board texts.
- **Interactive routing** in walkaround mode (X): from a pad, track end or
  via, segments at 0°, 45° and 90° follow the cursor and go around copper
  of other nets, non-plated holes, keep-out areas and the board edge with
  the clearances of the rules. Clicks fix segments, V places a via and
  changes to the opposite layer, / swaps the corner, Backspace takes back a
  segment; the target pad snaps to its centre. Track width and via sizes
  come from the net class (or a custom rule). The whole route is one undo
  step.
- **45° corners by default**: routes never bend at right angles (signal
  integrity and EMC), also where they continue a fixed segment or an
  existing track; **Allow 90° corners** in the toolbar permits right angles
  (the direct path is then an L).
- **Dragging tracks** (drag or D): a segment moves sideways and the tracks
  and vias at its ends follow.
- **Copper zones** (Z) with net, layers, priority, clearance, minimum width,
  thermal reliefs (gap and spoke width) or solid pads, island removal and
  hatched fill, edited by double-click; **keep-out areas** (K) that forbid
  tracks, vias, pads, zones or footprints. **Fill all zones** (Shift+B).
- **Ratsnest**: the shortest connections still to route, as dashed lines,
  updated after every change.
- **Board setup**: five **presets** (home etching 1 layer, standard 2 and 4
  layers, fine pitch 6 layers, thin 0.8 mm) that set the stack-up, the board
  minimums and the Default net class; a **stack-up editor** (copper layer
  count, board thickness, layer thickness, material, εr, finish); a
  rectangular **outline** from width and height. The **outline tool** (O)
  draws rectangles or polygons.
- **DXF import** for board outlines and mechanical layers: lines, arcs,
  circles, polylines with bulges, splines and ellipses, units from the file
  or chosen, a choice of DXF layers, replacing the old outline and moving
  the drawing to the origin.
- **Design rules** dialog: **net classes** (clearance, track width, via
  size, differential pair sizes) with name **patterns** (`+*V*` → Power),
  **board minimums** (clearance, track width, via diameter and drill,
  annular ring, hole, hole to hole, copper to edge, silkscreen width),
  **custom rules** with conditions such as `A.netclass == 'HV' &&
B.netclass != 'HV'` (properties of the items A and B, wildcards, units,
  `insideZone('name')`) checked for syntax as you type, and the
  **severity** of every check. Later custom rules win; nothing goes below
  the board minimums.
- **Design rules check** with an online mode (it runs again after every
  change), 25 checks — short, clearance, unrouted, track width, via
  diameter and drill, annular ring, hole size, hole to hole, copper to
  edge, missing or open outline, outside the board, keep-out, courtyard
  overlap, silkscreen on pads, silkscreen width, dangling tracks and vias,
  unfilled zones, duplicate designators, missing and extra footprints,
  pad nets that differ from the schematic, custom rule errors — markers on
  the board, a panel that zooms to each finding and **accepted findings**
  stored with the board. Every finding names where its limit comes from
  (net class, rule, board minimum).
- **Update the board from the schematic** (forward annotation): an ECO
  dialog lists new, removed and changed footprints, designators, values,
  links, new and removed nets, **renamed nets** (tracks keep their
  connection) and pad nets; changes can be left out. New footprints are
  placed in rows below the board. Parts that cannot be placed are listed
  with the reason.
- **Back annotation**: designators, values and footprints changed on the
  board go back to the schematic (also for sheets used more than once).
- **Cross-probing**: selecting symbols selects their footprints on the
  board and the other way round, across tabs.
- Command palette entries for the board commands; the DXF file dialog.
- **Engine API**: `pcb.drc` (full or by region), `pcb.exclude`,
  `pcb.ratsnest`, `pcb.fillZones`, `pcb.unfillZones`, `pcb.rules`,
  `pcb.setRules`, `pcb.validateRule`, `pcb.syncPreview`, `pcb.syncApply`,
  `pcb.backPreview`, `pcb.backApply`, `pcb.crossProbe`, `pcb.edit`,
  `pcb.place`, `pcb.routeStart`, `pcb.route`, `pcb.addTracks`,
  `pcb.presets`, `pcb.applyPreset`, `pcb.dxfPreview`, `pcb.importDxf` and
  `document.object`.
- **File format**: custom rules and DRC severities in the rules document,
  accepted DRC findings in the board, holes in filled zone areas (all
  optional; older files read unchanged).
- New crate `ew-pcb` with exact copper geometry (discs, stadiums, rounded
  polygons), an R-tree of the board, connectivity, the rule engine, the
  DRC, the zone filler (polygon operations with `i_overlay`), the router,
  board edits, the schematic diff, presets and the DXF reader; ADR-0008
  records the design.
- Performance budgets in CI: the full DRC of a 5,000-part board (200,000
  track segments) in 1.5 s, the online check of a 500-part board in 20 ms.
- A **Release snap** workflow adds a missing snap package to a published
  release (built from the tagged source, smoke-tested, with updated
  checksums). The release workflow skips the snap when the Snap Store is
  unreachable, as it was for the Linux x64 build of 0.7.1.
- Documentation: seven new guide pages (layout editor, schematic and board,
  board setup and outline, routing, zones, design rules, DRC) with
  screenshots, keyboard shortcuts of the layout editor, the engine API and
  file format references.

### Changed

- The view toolbar wraps onto a second row when it does not fit, instead of
  covering the side panels.
- Boards are no longer read-only in the inspector.

### Fixed

- Tests of the command-line tool ignore exit codes explicitly (a new lint
  of Rust 1.100 failed the build).

## [0.7.1] - 2026-11-12

The library release: symbols, footprints and components are drawn and
maintained in ElectronicWerk itself, with footprint wizards after IPC-7351
and library checks in the spirit of KiCad's library conventions. The
schematic editor gains a net navigator.

Version 0.7.0 was tagged but never published: its Linux builds could not
reach the Snap Store (see **Fixed**). 0.7.1 is the same release.

### Added

- **Library editor**: a project library opens in a tab next to sheets and
  boards, with **Symbols**, **Footprints** and **Components**, a search,
  **New**, **Duplicate**, **Rename** (every reference in the project follows)
  and **Delete** (it tells you where the item is still used). Every change is
  one undo step.
- **Symbol editor**:
  - drawing tools for pins, lines, rectangles, circles, polylines and texts,
    with snapping, moving, rotating, mirroring, duplicating and deleting;
  - pins with number, name, all twelve electrical types, nine graphic styles,
    direction, length and a hidden state; new pins count up by themselves
    and <kbd>R</kbd> turns the next pin;
  - a **pin table** that shares the selection with the drawing: edit cells in
    place, change type, style, direction, length or visibility of all
    selected pins at once, renumber them (`1, 2, 3 …`, `A1, A2 …`, with a
    step), delete them;
  - **Paste pin list**: pins from a datasheet table or a spreadsheet (number,
    name, type; KiCad's type letters work too);
  - **units** (add a copy, remove, choose) and **De Morgan bodies** per unit;
  - symbol properties: description, keywords, prefix, default value and
    footprint, datasheet, power symbol, pin number and name visibility, pin
    name offset, custom fields.
- **Footprint editor**:
  - pads of every kind (SMD, through-hole, non-plated hole, edge connector)
    and shape (circle, rectangle, oval, rounded rectangle, trapezoid,
    custom), with size, rotation, drill and slot, layers, mask and paste
    margins; a new pad copies the selected one;
  - a **pad table** with bulk edits and renumbering, and **pad arrays**
    (rows × columns with pitches and the first number);
  - graphics and texts on the silkscreen, fabrication, courtyard and copper
    layers with the usual line widths;
  - **Draw a courtyard around pads and body** with a margin;
  - **3D models**: path, offset, rotation, scale, hidden, and a **3D preview**
    for models of the base library that follows every change of the values;
  - footprint attributes (mounting, BOM, placement file, do not populate).
- **Footprint wizard** after the IPC-7351 land equations with three density
  levels (least, nominal, most) and a live preview: chips (0402 to 2512),
  gull-wing packages (SOIC, SSOP, TSSOP, LQFP), no-lead packages (DFN, QFN
  with exposed pad and reduced paste), BGAs (JEDEC row letters) and pin
  headers; 23 presets and KiCad-style names.
- **Component editor**: symbol, footprint, value, manufacturer, part number,
  datasheet, suppliers with order numbers and links, custom fields, a
  preview of symbol and footprint and a pin-to-pad table. Components appear
  in the schematic's symbol chooser and are placed with their value,
  footprint and order data as fields.
- **Library checks**: 30 checks for symbols, footprints and components
  (pins off the grid, duplicate pin numbers, hidden power pins, pads outside
  the courtyard, silkscreen over pads, SMD pads without paste, pins without
  pads, …) as errors, warnings and notes, in the item list, a **Checks** tab
  with **Show**, the wizard and the component editor, and for the whole
  library.
- **Net navigator** in the schematic editor: <kbd>Ctrl</kbd>/<kbd>⌘</kbd> +
  double-click on a label, power port, wire or pin lists every place of its
  net on every sheet (labels, power ports and symbols, sheet pins, component
  pins), grouped by sheet; a click jumps there, also to another sheet, and
  previous/next step through the list. **Show all places** in the status
  line reopens it for the highlighted net.
- Alternate body styles (De Morgan) in the data model: a symbol unit can have
  a second body, and a placed symbol chooses it (`alternate`). The KiCad
  import reads body style 2 of symbols and placed symbols instead of
  dropping it.
- Library components in the data model (`components` in a library).
- Engine API: `libedit.list`, `libedit.item`, `libedit.create`,
  `libedit.delete`, `libedit.rename`, `libedit.setProps`, `libedit.symbol`,
  `libedit.footprint`, `libedit.check`, `libedit.wizard`, `libedit.presets`,
  `view.item`, `library.model`, `schematic.components`; `schematic.place`
  takes a `component`, and `schematic.net` replies with the net's `places`.
- Documentation: new guide pages for the library editor, symbols,
  footprints, the footprint wizard, components and library checks, the net
  navigator, new keyboard shortcuts, the engine API and the file format, and
  ADR-0007.

### Fixed

- Release builds: the Linux builds wait up to about ten minutes for the Snap
  Store and, if it stays unreachable, publish every other Linux package
  without the snap instead of stopping the whole release.

## [0.6.2] - 2026-11-09

The schematic release: sheets become editable, with an electrical rules
check that gives the same answers as KiCad, net highlighting, find and
replace, annotation, exports and a guide for a first schematic.

Versions 0.6.0 and 0.6.1 were tagged but never published: their release
smoke tests failed on Windows and on Intel Macs (see **Fixed**). 0.6.2 is
the same release with both fixes.

### Added

- **Schematic editor** in the sheet view: a tool palette for symbols, wires,
  buses, net, global and hierarchical labels, power ports, no-connect flags,
  junctions, texts and sheets, with grid snapping and live previews;
  selecting, dragging with rubber-banding (straight wires get a corner,
  labels and power ports move along), moving, rotating, mirroring, deleting,
  copy, cut, paste and duplicate across sheets; an editable inspector
  (designator, value, footprint, parameters, flags, label kinds, power port
  symbols, texts, sheet names); renaming by double-click; every edit is one
  undo step. See [Drawing schematics](https://ujap1994.github.io/ElectronicWerk/guide/schematic-editor).
- Automatic junctions: added where three or more connections meet and
  removed when no longer needed; crossing wires never get one.
- The symbol chooser lists the project library and searches the base
  library; a chosen base-library symbol is copied into the project.
- Starter symbols in every new project (R, C, C_Polarized, L, D, LED,
  Q_NPN_BCE, Conn_01x02, Conn_01x03, SW_Push, PWR_FLAG).
- Hierarchical sheets: draw a sheet symbol, add its pins from the
  hierarchical labels of the sheet, open it from the inspector.
- Annotation: all sheets or one, only unannotated or all, rows or columns,
  optionally starting each sheet at its number × 100; multi-unit parts and
  reused sheets are handled.
- Find and replace across all sheets; net highlighting across sheets.
- The ERC panel below the drawing: filters, automatic updates after changes,
  click to zoom to a problem on any sheet, fixes for unannotated symbols and
  wire ends off the grid; check settings with severities and a clickable pin
  type matrix. See [Electrical rules check](https://ujap1994.github.io/ElectronicWerk/guide/erc).
- Exports: KiCad netlist, CSV netlist, bill of materials (CSV), SVG of a
  sheet and a PDF of all sheets. See
  [Schematic exports](https://ujap1994.github.io/ElectronicWerk/guide/schematic-exports).
- Beginner aids: a guide for the first schematic that ticks itself off,
  tooltips and status hints for every tool, and a grid and snapping
  assistant that finds and fixes wire ends off the grid.
- Schematic commands in the command palette.
- Engine methods `schematic.*` (erc, ercSettings, setErcSettings, net,
  symbols, symbol, place, wire, add, move, dragInfo, orient, delete, copy,
  paste, annotate, find, replace, syncSheetPins, snapToGrid, netlist, bom);
  `document.add` takes the position and size of a new sheet symbol.
- New crate `ew-schematic`: the connectivity of all schematics across sheets
  and the hierarchy (wires, junctions, local, global and hierarchical labels,
  power symbols, sheet pins, one instance per sheet placement) with KiCad's
  net naming. On a real 15-sheet project, all 480 connected nets match the
  netlist KiCad exports.
- Electrical rules check (ERC) in `ew-schematic`: KiCad's pin type matrix,
  unconnected pins, conflicting drivers, power inputs without a source,
  undriven inputs, dangling wires, labels and no-connect flags, unmatched
  hierarchical labels and sheet pins, net name conflicts, duplicate and
  missing designators (multi-unit aware), missing symbols and sheets, and
  wire ends off the grid. Every check's severity and every matrix cell can be
  changed in the rules document (`erc`, stored only where it differs from
  the defaults). On the demo project and a real project it reports the same
  errors as KiCad 10.
- The KiCad import takes over the ERC settings of the `.kicad_pro` file
  (check severities and pin type matrix).
- Placed symbols resolve their designator per sheet instance
  (`instances`, keyed by the path of sheet symbol ids).

### Fixed

- The release smoke test starts the 3D mesh check only once and gives it
  three minutes: under Rosetta, several checks started at the same time
  and compiled OpenCASCADE in parallel until the test timed out.
- 3D previews in packaged builds: OpenCASCADE is always loaded as CommonJS,
  also when the app folder lies below a `package.json` that declares ES
  modules (this made the Windows release smoke test fail).
- A long name of the hovered object no longer makes the drawing area wider,
  so fitting the view gives the same zoom wherever the mouse is.
- KiCad import: symbols that are mirrored and turned by 90° or 270° were
  placed with their pins swapped (KiCad turns before it mirrors).

### Changed

- The smoke test of packaged builds also tessellates a STEP model with the
  bundled OpenCASCADE, so every release checks the 3D pipeline on every
  platform.
- Sheets are no longer read-only; boards stay read-only until the layout
  editor.
- The dotted grid of a sheet starts at the top-left page corner (as in
  KiCad), so imported drawings lie on it.
- CI caches the Electron download and retries it when GitHub's release
  downloads time out.

## [0.5.0] - 2026-11-08

The library release: the symbols, footprints and 3D models of the KiCad
libraries in one searchable base library, with 2D and 3D previews and a
deduplication engine that works for any source.

### Added

- **Library manager** (start screen, project toolbar, **View → Library…**,
  <kbd>Ctrl</kbd>/<kbd>⌘</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>, command
  palette): full-text search over symbols, footprints and 3D models with
  filters (kind, library, mounting, with 3D model, duplicates, merged
  entries), a virtualized result list for tens of thousands of entries, and
  the details of every entry.
- **Previews:** symbols (with unit selection) and footprints in 2D with the
  sheet and board engine; 3D models and footprints with their model on a
  board in 3D (three.js), placed with the footprint's offset, rotation and
  scale.
- **Add to project library:** copies symbols (with their default footprint)
  and footprints into the project library as one undoable step.
- **Deduplication engine** (`ew-library`), independent of the source:
  canonical fingerprints of footprints (pads and graphics, centred and
  turned, 1 µm), symbols (pins and body) and 3D meshes; exact duplicates
  (merged), near duplicates (pads within 0.05 mm, same pads with other
  graphics, same name with another drawing, same mesh in other colours) and
  aliases; a **Duplicates** tab to review groups side by side; decisions
  kept in `decisions.json` across rebuilds; a reproducible report
  (`dedup-report.json`, `dedup-report.md`).
- **Library setup:** download the KiCad library from a GitHub library
  release (index first, 3D models per 3D library on demand, every file
  checked against its SHA-256 checksum) or build it from a local KiCad
  installation or library checkouts in a few seconds.
- **3D models:** STEP models are tessellated to GLB with OpenCASCADE
  (WebAssembly) — in bulk for library releases, on demand in a worker thread
  for local libraries — and cached.
- Commands `ewerk library build`, `info`, `search`, `duplicates`, `pack` and
  `install`; engine methods `library.*`.
- **Library** workflow: builds the library from the official KiCad
  libraries (GitLab) and publishes it as a separate release
  (`library-kicad-<version>-r<run>`, CC-BY-SA 4.0 with the KiCad libraries
  exception).
- Documentation: The base library, Duplicates, Building the base library,
  the `ewerk library` commands and `library.*` methods, ADR-0005.

### Performance

- Every search over the KiCad 10 libraries (45,643 entries) answers in
  0.1–15 ms (Apple M3); the CI budget checks 50,000 synthetic entries.
- The index builds in 6.6 s; all 7,257 STEP models tessellate in 7.4 minutes
  on eight cores. The packs are 42 MB (index) and 220 MB (3D models, 105
  packs).

## [0.4.0] - 2026-11-08

The KiCad release: KiCad projects become ElectronicWerk projects in one step,
with a detailed import report, and netlists from KiCad and other tools can be
compared with a board and applied.

### Added

- **KiCad project import** (KiCad 6 to 10; KiCad 10 is the reference) from
  the start screen, **File → Import KiCad Project…** or the command palette.
  The import dialog takes a project name and location; the KiCad files are
  only read.
  - Schematics with their hierarchy, placed symbols (fields, units,
    mirroring), wires, buses, bus entries, junctions, no-connect flags, local,
    global and hierarchical labels, texts, graphics and title blocks.
  - Symbols from the design and from the project's own libraries, with units,
    pins, pin name and number settings, and derived symbols.
  - The board: stackup, footprints (every pad shape, drills and slots,
    clearances, graphics, texts, attributes, 3D model references), tracks and
    arc tracks, vias, zones with their filled areas, keep-outs, graphics,
    texts and the outline.
  - Net classes, assignments, constraints and text variables from the
    `.kicad_pro` file; project libraries from the library tables.
  - Symbols and footprints are linked as components.
- **Import report** with counts, findings by severity (error, warning, note),
  21 stable codes and translated titles, also written into the project as
  `kicad-import-report.md`.
- **KiCad library import** into a project library from the project tree:
  `.kicad_sym`, `.kicad_symdir`, `.pretty` and `.kicad_mod`; existing names
  are skipped, and the import is one undoable step.
- **Netlists**: KiCad `.net`, KiCad XML and CSV (with header detection) are
  compared with a board by connectivity, with a table of differences, and
  can be applied to the board as one undoable step (**Import netlist…** in
  the board's context menu or the command palette).
- Commands **`ewerk import kicad`**, **`ewerk import library`** and
  **`ewerk import netlist`** (exit code 1 if the board differs from the
  netlist), and engine methods `import.kicad`, `import.kicadProbe`,
  `import.library` and `import.netlist`.
- The file format keeps the **filled areas of zones** (`filled`) and the
  **pin text settings of symbols** (`pinText`); both are optional, so the
  format stays at version 1.
- A synthetic KiCad 10 test project (`crates/ew-kicad/tests/fixtures/blinky`,
  generated by `scripts/make-kicad-fixture.py`), used by the tests and the
  documentation, and local-only regression tests for real projects and the
  official libraries.
- Documentation: [Importing KiCad projects](https://ujap1994.github.io/ElectronicWerk/guide/import-kicad),
  [Netlists](https://ujap1994.github.io/ElectronicWerk/guide/netlists),
  the import commands and methods in the references, and
  ADR-0004 (KiCad import).

### Changed

- The 2D view draws filled zones solid (and unfilled ones hatched), honours
  hidden pin names and numbers, puts pin names above the pin line when their
  offset is 0, and keeps texts upright when a symbol or footprint is turned
  by 180°.

### Performance

- A real 4-layer, multi-sheet KiCad 10 project (480 nets) imports in 0.08 s,
  and all official KiCad libraries (22,916 symbols, 15,470 footprints) are
  read in 5.6 s (Apple M3).

## [0.3.0] - 2026-11-08

The viewer release: schematic sheets and boards open in a fast 2D view drawn
by the graphics card, with layers, selection and a property inspector.

### Added

- **2D view** for schematic sheets and boards. Documents open in tabs from the
  project tree (double-click, <kbd>Enter</kbd>, **Open** in the context menu)
  or the details panel, and remember their view while the project is open.
- **Navigation** with mouse (wheel zoom around the cursor, middle/right-drag
  or <kbd>Space</kbd>+drag to pan), trackpad (two-finger pan, pinch zoom) and
  keyboard (arrows, <kbd>+</kbd>/<kbd>-</kbd>, <kbd>Home</kbd> to fit,
  <kbd>F</kbd> to zoom to the selection); animated zoom, a grid that adapts
  to the zoom level, and the cursor position in the project's units.
- **Selection** by click (pads before tracks before footprints before zones,
  objects on the active layer first), <kbd>Shift</kbd>/<kbd>Ctrl</kbd>/<kbd>⌘</kbd>
  to add or toggle, **box selection** (left to right: inside; right to left:
  touching), **lasso selection**, select all and hover highlighting.
- **Inspector** with the read-only properties of tracks, vias, footprints,
  pads, zones, texts, graphics, symbols, pins, fields, wires, buses, labels,
  power ports and sheets, in the project's units.
- **Layer panel** for boards: visibility, colours, active layer, opacity,
  _Show all_ / _Only active_, highlighting of the active layer, and a **view
  from the bottom**. Sheets get a **Display** panel for wires, labels,
  symbols, pins, fields, the title block and more.
- Sheets show the paper, a frame and a title block with resolved text
  variables, and follow the light or dark theme.
- Engine methods **`view.scene`** (everything the view draws, as JSON
  metadata plus one binary buffer) and **`view.object`** (inspector
  properties); `ewerk bench` also measures the board scene.
- A viewer benchmark (end-to-end, in CI on macOS) and a scene budget test.

### Changed

- The synthetic designs (and the demo project template) point net labels
  away from their symbols and keep every row on the sheet.
- Without a usable graphics card, the app falls back to Chromium's software
  WebGL renderer.

### Performance

- The L reference design (5,000 parts, about 590,000 primitives) opens in the
  view in 0.2 s and pans and zooms at 60 fps with about 0.2 ms of CPU time per
  frame (Apple M3); the XL design (2.3 million primitives) also keeps 60 fps.

## [0.2.0] - 2026-11-08

The project release: create, organise, save and archive projects with
schematics, a board, a library, design rules and output jobs, stored in an
open, git-friendly file format, with unlimited undo, an autosave journal and
crash recovery.

### Added

- **Projects** (Altium/KiCad style): a project folder with a `.ewproj` file,
  schematic sheets, a board, a project library, design rules and output jobs.
- **New-project wizard** with name, location and storage, five templates
  (empty, 2-layer board, 4-layer board, Arduino-style shield, demo project)
  and board settings (size, copper layers, thickness, units).
- **Project workspace** with toolbar, **project tree** (sheet hierarchy,
  documents by kind, other and generated files, context menus, in-place
  rename, keyboard navigation) and details for the project, sheets (paper,
  title block), the board (stack-up), design rules, output jobs and files.
- **Project properties** and **text variables** (`${NAME}`, with the built-in
  `PROJECT_NAME`, `REVISION`, `CURRENT_DATE`, `SHEET_NAME`, `FILENAME`).
- **Open**, **Open Recent** (with "Not found" and "Unsaved changes" badges),
  **Save**, **Save As**, **Save a Copy**, **Archive** (ZIP), **Close** and
  **Check project**, in the menus, the toolbar and the command palette.
  Opening `.ewproj` files from the file manager or the command line.
- **Unlimited undo and redo** (limited only by memory) for every change.
- **Autosave journal** and **crash recovery**: after an engine crash the
  project is reopened and restored automatically; after a crash of the whole
  app, opening the project offers to restore the unsaved work.
- A prompt about unsaved changes when closing a project or the window.
- Documents created from templates are named in the language of the user
  interface, and the findings of **Check project** are shown in German or
  English.
- **Native file format**: deterministic, diff-friendly JSON with integer
  nanometre coordinates, UUIDs, schema versions, a migration framework,
  atomic multi-file saves and validation.
- `ewerk project new|info|validate|archive|upgrade|templates`, `ewerk rpc`
  (line-based JSON-RPC session), `ewerk synth` (synthetic S/M/L/XL reference
  designs) and `ewerk bench`.
- Engine API: 26 new methods for projects, documents and editing, plus
  change-set events (see the Engine API reference).
- Performance budgets in CI: the synthetic L design (5,000 parts, 200,000
  track segments) opens in well under 3 s and saves in under 1 s.
- Documentation: Projects, Project tree and properties, Undo/autosave/recovery,
  File format, Benchmarks, and an updated CLI and Engine API reference;
  ADR-0002 (data model, file format and transactions).

## [0.1.0] - 2026-11-07

The foundation release: the secure application shell, the Rust engine, the
quality gates and the delivery pipeline that every later feature builds on.

### Added

- Desktop app shell (Electron) with secure defaults: sandboxed renderer,
  context isolation, a strict Content Security Policy and a custom `app://`
  scheme.
- Single-instance lock; closing the window quits the app on every platform.
- Rust engine (`ew-core`) running in a crash-isolated `utilityProcess`, with
  automatic restart and a direct MessagePort channel to the UI.
- `ewerk` command-line interface with `info`, `methods` and `call`.
- Start screen, status bar with live engine status, and a settings dialog
  (language and appearance).
- German and English UI, following the system language by default and
  switchable at runtime.
- Light and dark appearance, following the system by default.
- Lint gates with zero warnings (ESLint strict type-checked, TypeScript strict,
  Stylelint, markdownlint, Prettier, rustfmt, Clippy pedantic, cargo-deny,
  actionlint, commitlint) and a custom rule against hard-coded UI text.
- Test stack: Rust unit tests, Vitest unit and integration tests, and
  Playwright end-to-end tests for Electron.
- CI on Windows, macOS and Linux.
- Project icon (SVG master) with generated raster files for the window, Dock,
  taskbar, installers, favicon, README, documentation and release pages.
- Update notice: compares the installed version with the newest GitHub release,
  shows the release notes, offers "Skip this version" and opens the download
  page. Nothing is ever installed automatically. Can be turned off in the
  settings or run manually from the menu.
- Command palette (Cmd/Ctrl+K or Cmd/Ctrl+Shift+P) with commands for settings,
  language, appearance, updates and help.
- Packaged-app smoke test (`--smoke-test`) for the release pipeline.
- Release packages for Windows (installer and portable, x64 and arm64), macOS
  (dmg and zip for universal, Apple Silicon and Intel) and Linux (AppImage,
  deb, rpm, pacman, tar.gz, Snap and Flatpak, x64 and arm64), plus `ewerk`
  command-line archives and `SHA256SUMS.txt`.
- Documentation site with guides for installation, first start, settings,
  command palette, updates, keyboard shortcuts and troubleshooting, and
  references for the CLI, the engine API, the architecture and the release
  process ([ujap1994.github.io/ElectronicWerk](https://ujap1994.github.io/ElectronicWerk/)).
  **Help → Documentation** opens it.

[Unreleased]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.28.0...HEAD
[0.28.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.27.0...v0.28.0
[0.27.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.26.0...v0.27.0
[0.26.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.25.0...v0.26.0
[0.25.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.24.0...v0.25.0
[0.24.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.23.0...v0.24.0
[0.23.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.22.0...v0.23.0
[0.22.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.21.0...v0.22.0
[0.21.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.20.0...v0.21.0
[0.20.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.19.1...v0.20.0
[0.19.1]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.19.0...v0.19.1
[0.19.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.18.0...v0.19.0
[0.18.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.17.1...v0.18.0
[0.17.1]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.16.0...v0.17.1
[0.16.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.15.1...v0.16.0
[0.15.1]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.15.0...v0.15.1
[0.15.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.14.1...v0.15.0
[0.14.1]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.14.0...v0.14.1
[0.14.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.6.2...v0.7.1
[0.6.2]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.5.0...v0.6.2
[0.5.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Ujap1994/ElectronicWerk/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Ujap1994/ElectronicWerk/releases/tag/v0.1.0
