//! One-line summaries of the engine methods, for `ewerk methods --json`,
//! the MCP server and other self-describing clients. The details are in
//! the engine API reference (`docs/reference/engine-api.md`).

use serde_json::{Value, json};

/// The address of the engine API reference.
pub const REFERENCE: &str = "https://ujap1994.github.io/ElectronicWerk/reference/engine-api";

/// Every method with its summary, in the order of [`crate::rpc::METHODS`].
pub const SUMMARIES: &[(&str, &str)] = &[
    (
        "calc.eSeries",
        "`calc.eSeries {\"value\", \"series\"?: E3…E192 (E24)}` → `{\"nearest\", \"below\", \"above\", \"error\", \"tolerance\"}`: the preferred values (IEC 60063) next to a value; `error` in percent. No project needed.",
    ),
    (
        "calc.divider",
        "`calc.divider {\"vin\", \"vout\", \"series\"?, \"minTotal\"? (1 kΩ), \"maxTotal\"? (1 MΩ), \"count\"? (8)}` → `{\"ratio\", \"pairs\": [{r1, r2, vout, error, current, power}]}`: resistor pairs from a series for a voltage divider (R1 on top), smallest error first.",
    ),
    (
        "calc.regulator",
        "`calc.regulator {\"vref\", \"vout\", \"iadj\"? (0), \"series\"?, \"minLower\"? (100 Ω), \"maxLower\"? (1 MΩ), \"count\"?}` → `{\"pairs\": [{upper, lower, vout, error, current}]}`: feedback resistors of an adjustable regulator, Vout = Vref · (1 + upper/lower) + Iadj · upper.",
    ),
    (
        "calc.track",
        "`calc.track {\"current\" | \"width\", \"thickness\"? (35 µm), \"rise\"? (10 °C), \"ambient\"? (25 °C), \"length\"? (10 mm), \"standard\"?: ipc2152 | ipc2221, \"placement\"?: external | internal}` → `{\"current\", \"width\", \"area\", \"resistance\", \"voltageDrop\", \"power\", \"temperature\", \"notes\"}`: the width a current needs or the current a width carries. IPC-2152 is the fit of its figure 5-2 (no modifiers); `notes` name limits of the fit.",
    ),
    (
        "calc.via",
        "`calc.via {\"drill\", \"plating\"? (25 µm), \"length\"? (1.6 mm), \"rise\"?, \"ambient\"?, \"standard\"?}` → `{\"current\", \"area\", \"resistance\", \"voltageDrop\", \"power\", \"notes\"}`: the current a via barrel carries.",
    ),
    (
        "calc.fusing",
        "`calc.fusing {\"width\" (+ \"thickness\"?) | \"drill\" (+ \"plating\"?), \"time\"? (1 s), \"ambient\"?}` → `{\"current\", \"area\", \"notes\"}`: the current that melts a track or via barrel in that time (Onderdonk; no heat leaves, so for short pulses).",
    ),
    (
        "compare.documents",
        "`compare.documents {\"doc\", \"base\", \"target\"?}` → `{\"base\", \"target\", \"entries\", \"properties\", \"counts\"}`: two versions of a schematic, board or other document compared object by object. A version is `{\"kind\": \"current\"}` (default target), `{\"kind\": \"saved\"}`, `{\"kind\": \"file\", \"path\"}` or `{\"kind\": \"text\", \"text\", \"label\"?}` (a Git revision). Entries: `{status: added|removed|changed, kind, id, label, fields?, bounds?, baseBounds?}`.",
    ),
    (
        "compare.files",
        "`compare.files {\"base\", \"target\"}` → `{\"entries\", \"properties\", \"counts\"}`: two document files of one kind (`.ewsch`, `.ewpcb` …) compared without a project (no bounds).",
    ),
    (
        "datasheet.read",
        "`datasheet.read {\"path\"}` → `{\"title\", \"author\", \"subject\", \"encrypted\", \"bookmarks\", \"pages\": [{number, width, height, scanned}]}`: opens a PDF datasheet (no project needed).",
    ),
    (
        "datasheet.page",
        "`datasheet.page {\"path\", \"page\"}` → `{\"number\", \"width\", \"height\", \"lines\": [{text, bbox, size, angle, words}], \"rules\", \"scanned\"}`: the text of one page with positions in points from the top left.",
    ),
    (
        "datasheet.text",
        "`datasheet.text {\"path\", \"from\"?, \"to\"?}` → `{\"pages\": [{page, text, scanned}]}`: the plain text of pages, line by line (for AI agents).",
    ),
    (
        "datasheet.extract",
        "`datasheet.extract {\"path\"}` → a part draft `{name, manufacturer, mpn, description, datasheet, packages: [{name, family, pins, exposedPad, dimensions: {A, b, D, E, E1, e, L …: {min?, nom?, max?, source?}}}], pins: [{name, numbers: {package: [pads]}, kind, function, source?}], notes}` recognised in the datasheet; every value keeps its page and box.",
    ),
    (
        "part.preview",
        "`part.preview {\"draft\", \"package\", \"options\"?, \"model\"?}` → `{symbol, footprint, component, wizard, warnings, findings, step?}`: the part the generator makes for one package of a draft, with the library checks and, with `model: true`, the 3D model as STEP text. Options: density (least | nominal | most), name, footprint, splitAbove, unitSize.",
    ),
    (
        "part.draftSave",
        "`part.draftSave {\"draft\", \"path\"?}` → `{\"path\"}`: writes a part draft as JSON — by default to parts/<name>.part.json in the project, else next to its datasheet — so an AI agent or a person can correct it.",
    ),
    (
        "part.draftLoad",
        "`part.draftLoad {\"path\"}` → the part draft of a JSON file written by part.draftSave (and corrected by an agent).",
    ),
    (
        "part.duplicates",
        "`part.duplicates {\"draft\", \"package\"}` → `{matches, related}`: parts of the project libraries and the base library with the draft's name or part number; `matches` also have nearly the same pads (the same numbers, centres within 0.15 mm), `related` are the part in other packages.",
    ),
    (
        "part.generate",
        "`part.generate {\"draft\", \"package\", \"options\"?, \"doc\"?, \"model\"?}` stores the symbol, footprint and component in a project library (default: the first) as one undo step and writes the 3D model to models/<footprint>.step (unless model is false). Taken names get a suffix. Returns `{symbol, footprint, component, model, warnings}`.",
    ),
    (
        "outputs.panelPreview",
        "{\"settings\": {columns, rows, separation: mouseBites | vScore, gap, rails: none | topBottom | leftRight | all, railWidth, fiducials, toolingHoles, tabs, tabWidth} (nm), \"board\"?} → {size (mm), boards, warnings, svg}: the panel an output job with these settings makes.",
    ),
    (
        "project.statistics",
        "The design in numbers: schematic (sheets, parts, pins, nets), bill of materials (lines, parts, DNP, missing footprints or part numbers) and every board (size, area, layers, footprints by side and mounting, pads, holes by drill size, vias, track length per layer, smallest track, via and hole, density, routing completion).",
    ),
    (
        "assembly.mark",
        "{\"designators\", \"placed\", \"board\"?}. Ticks parts off as placed (or not) in the current build of the assembly assistant; saved at once in assembly.json. Raises an assembly event.",
    ),
    (
        "assembly.plan",
        "{\"board\"?, \"order\"?: \"size\" | \"value\" | \"count\" | \"designator\", \"firstSide\"?: \"top\" | \"bottom\"}. The assembly steps: groups of parts with the same side, mounting, value, footprint and part number, small SMD parts first, with the progress of the current build.",
    ),
    (
        "assembly.reset",
        "{\"board\"?, \"completed\"?}. Starts the build again (with completed: the build is finished and counted).",
    ),
    (
        "block.delete",
        "`{\"name\", \"folder\"?}` → `{\"deleted\"}`: removes a design block from the block folder (no project needed).",
    ),
    (
        "block.list",
        "`{\"folder\"?}` → `[{\"name\", \"description\", \"file\", \"parts\", \"designators\", \"layout\", \"footprints\", \"tracks\", \"vias\"}]`: the design blocks of the block folder (`blocks` beside the base library, `EW_BLOCKS_DIR`, or `folder`), by name. No project needed.",
    ),
    (
        "block.place",
        "`{\"name\" | \"file\", \"doc\", \"at\"?, \"board\"?, \"boardAt\"?, \"folder\"?}` (`place-block`) → `{\"select\", \"parts\", \"designators\", \"library\": {\"added\", \"existing\"}, \"board\": {\"doc\", \"select\", \"group\", \"footprints\", \"tracks\", \"vias\", \"skipped\"} | null}`: places a design block on the sheet `doc` with its top-left corner at `at` (default: beside the sheet's content). Parts whose designators are taken are numbered on; library items the project lacks are added to its first library (the project's own items of the same name are kept). If the block has a layout and the project a board, its footprints are added as the board update would add them (with the schematic's nets), at the block's positions with the top-left one at `boardAt` (default: 10 mm below the board), with the block's tracks and vias on the new nets, all in one group named after the block. One undo step.",
    ),
    (
        "block.save",
        "`{\"doc\", \"ids\", \"name\", \"description\"?, \"board\"?, \"folder\"?}` → the block as in `block.list`: saves the objects `ids` of the sheet `doc` (parts, wires, labels, ports, texts, drawings) as a design block, with the library symbols and footprints they use and, from `board` (default: the first board), their footprints with the tracks and vias of nets only they use and of their other nets what lies within 1 mm of their pads. A block of the same name is replaced.",
    ),
    (
        "board3d.export",
        "`board3d.export {\"doc\", \"path\", \"format\"?, \"origin\"?, \"includeDnp\"?, \"units\"?}` writes the board as a 3D model to `path` (absolute): `format` `step` (default), `glb` or `vrml`; `origin` `drill` (default), `center` or `absolute`; `units` (VRML) `mm` (default), `m` or `inch`. The reply:",
    ),
    (
        "board3d.packageMesh",
        "`board3d.packageMesh {\"doc\", \"footprint\"}` → `{\"success\", \"meshes\"}`: a body for a part without a 3D model, guessed from its footprint (a chip from two pads, gull-wing or no-lead terminals around a body, a ball grid, a DIP or TO package, else a block), as meshes in millimetres with z up, one per colour, in the form of the STEP tessellation.",
    ),
    (
        "board3d.parts",
        "`board3d.parts {\"doc\"}` → `{\"parts\", \"models\"}`: only the parts, for live updates while parts move (about 7 ms for 5,000 parts). Every part:",
    ),
    (
        "board3d.resolve",
        "`board3d.resolve {\"path\"}` → `{\"path\", \"file\"?, \"format\"?, \"entry\"?, \"mesh\"?}`: where a model path was found — a `file` on this computer (`format` `step` or `vrml`), the base library's model `entry` with the hash of its `mesh` in the mesh cache, both, or neither. See Parts and their 3D models for the search order.",
    ),
    (
        "mechanical.list",
        "`mechanical.list {\"doc\"}` → `{\"bodies\": [{id, name, path, file, exists, kind, position (nm), rotation (degrees), hidden, opacity, check, matrix}], \"clearance\" (mm)}`: the mechanical bodies of a board's 3D assembly (enclosure parts, panels, screws, carrier boards).",
    ),
    (
        "mechanical.add",
        "`mechanical.add {\"doc\", \"file\", \"name\"?, \"kind\"?, \"position\"? [x, y, z] nm, \"rotation\"? [x, y, z] degrees}` → `{\"id\", \"path\"}`: copies a STEP file into the project's mechanical/ folder and places it (default: at the board's centre). Kinds: enclosure, lid, panel, screw, carrier, other.",
    ),
    (
        "mechanical.update",
        "`mechanical.update {\"doc\", \"id\", \"name\"?, \"kind\"?, \"position\"?, \"rotation\"?, \"hidden\"?, \"opacity\"? (5–100), \"check\"?}`: changes a body as one undo step.",
    ),
    (
        "mechanical.remove",
        "`mechanical.remove {\"doc\", \"ids\"}`: removes bodies (their files stay in mechanical/).",
    ),
    (
        "mechanical.check",
        "`mechanical.check {\"doc\", \"clearance\"? (mm), \"defaultHeight\"? (mm)}` → `{findings, hits, errors, warnings, tessellate, unchecked, standIns, milliseconds}`: the enclosure check — overlaps (mechanical-collision) and clearances below the minimum (mechanical-clearance) of the board and every populated part against the checked bodies, as design rules findings with a 3D `point`. Parts without a model are boxes of their courtyard and height.",
    ),
    (
        "mechanical.enclosure",
        "`mechanical.enclosure {\"doc\", \"spec\"?, \"margin\"? (mm)}` → `{\"ids\", \"spec\"}`: makes a simple box enclosure (bottom shell with bosses under the mounting holes, flat lid) that fits the board and adds both as bodies.",
    ),
    (
        "mechanical.section",
        "`mechanical.section {\"doc\", \"z\"?}` → `{\"z\", \"polygons\": [[outline, holes…]] (mm)}`: the cross-section of the checked bodies with the plane z (mm above the board's bottom face, default the middle of the board).",
    ),
    (
        "mechanical.outline",
        "`mechanical.outline {\"doc\", \"clearance\"? (mm), \"apply\"?}` → `{\"outline\" (mm), \"replaced\"}`: the room inside the enclosure at the board plane, shrunk by the clearance (default the rules' minimum), as the new board outline (cut-outs stay). With `apply: false` it only reports the outline.",
    ),
    (
        "mechanical.areas",
        "`mechanical.areas {\"doc\", \"step\"? (mm), \"quantum\"? (mm)}` → `{\"keepouts\", \"heights\": [{side, height}], \"removed\"}`: keep-out areas where enclosure material crosses the board, and height areas (keep-outs with a maximum part height) from rays to the enclosure over each side; replaces the areas it made before.",
    ),
    (
        "system.info",
        "`system.info {\"doc\"}` → `{id, name, boards: [{id, name, source, quantity, position, rotation, hidden, local, project, root, loaded, error?, board, boardId, size, connectors}], links, cables, aliases, exclusions}`: a system of several boards with every board as read (boards of other projects are read from their files).",
    ),
    (
        "system.importReference",
        "`system.importReference {\"doc\", \"source\", \"name\"?}` → `{\"id\", \"path\", \"report\"}`: imports an open design (KiCad project or Eagle board, for example a reference board) as its own project in systems/references/<name>/ and adds its board to the system.",
    ),
    (
        "system.scene",
        "`system.scene {\"doc\"}` builds the system's 3D assembly like board3d.scene: the meshes of every shown board at its place in one buffer, the parts with their models (paths of other projects as their files) and the boards' enclosure bodies as parts, plus `boards` with their bounds.",
    ),
    (
        "system.stack",
        "`system.stack {\"doc\", \"link\", \"gap\"?}` → `{board, position, rotation, gap}`: places the connection's second board so its connector mates the first one's: turned (and over, when both connectors face the same way) to put the pins on each other, `gap` mm away (default: the height of the first connector's model, else 8.5 mm).",
    ),
    (
        "system.export",
        "`system.export {\"doc\", \"path\"}` → `{path, bytes, notes}`: writes the system's 3D assembly as one STEP file: every shown board's assembly with its enclosure at its place.",
    ),
    (
        "system.bom",
        "`system.bom {\"doc\"}` → `{\"lines\": [{kind, quantity, value, footprint, designators, length?}]}`: the system's bill of materials — every board's parts times the board's quantity, the boards, and per cable its type, the housings of its ends and its wires by gauge and colour with their total length.",
    ),
    (
        "system.wiring",
        "`system.wiring {\"doc\", \"cable\"}` → `{\"rows\": [{number, id, from, fromPin, to, toPin, signal, color, gauge, length}]}`: the wiring list of a cable (signals from the boards where the wire has none).",
    ),
    (
        "system.outputs",
        "`system.outputs {\"doc\", \"dir\"?, \"kinds\"?}` → `{\"files\"}`: writes the system's outputs into `dir` (default outputs/<system>/): the bill of materials (CSV), the connection report (CSV and HTML), per cable the wiring list (CSV) and the harness drawing (PDF and SVG), and the 3D assembly (STEP). `kinds` picks some of bom, connections, wiring, harness, step.",
    ),
    (
        "system.addBoard",
        "`system.addBoard {\"doc\", \"source\": {\"kind\": \"local\", \"doc\"} | {\"kind\": \"project\", \"path\", \"board\"?}, \"name\"?, \"quantity\"?, \"position\"?}` → `{\"id\"}`: adds a board of this project or of another project (path to its folder or .ewproj, stored relative) to the system.",
    ),
    (
        "system.updateBoard",
        "`system.updateBoard {\"doc\", \"id\", \"name\"?, \"quantity\"?, \"position\"? [x, y, z] nm, \"rotation\"? [x, y, z] degrees, \"hidden\"?}`: changes a board of the system (its place in the 3D assembly: z is its bottom face).",
    ),
    (
        "system.removeBoard",
        "`system.removeBoard {\"doc\", \"id\"}`: removes a board with its connections; cable ends on it become free ends.",
    ),
    (
        "system.connectors",
        "`system.connectors {\"doc\", \"board\", \"all\"?}` → `{\"connectors\": [{designator, footprint, value, side, pins, signals}]}`: the connectors of a system board (by designator prefix and footprint name; `all: true` lists every footprint).",
    ),
    (
        "system.pins",
        "`system.pins {\"doc\", \"board\", \"designator\"}` → `{designator, footprint, value, side, pins: [{number, net?, power, at}]}`: the pins of a connector with their signals.",
    ),
    (
        "system.addLink",
        "`system.addLink {\"doc\", \"a\": {board, designator}, \"b\": {board, designator}, \"pairing\"?: number | mirrored | position}` → `{\"id\"}`: two connectors that mate directly (stacked boards, board-to-board connectors).",
    ),
    (
        "system.updateLink",
        "`system.updateLink {\"doc\", \"id\", \"a\"?, \"b\"?, \"pairing\"?}`: changes a connection.",
    ),
    (
        "system.removeLink",
        "`system.removeLink {\"doc\", \"id\"}`: removes a connection.",
    ),
    (
        "system.addCable",
        "`system.addCable {\"doc\", \"name\"?, \"part\"?, \"length\"? nm, \"ends\"?: [{label?, connector?: {board, designator}, housing?}], \"wires\"?: [{from: {end, pin}, to: {end, pin}, signal?, color?, gauge?, length?}]}` → `{\"id\", \"ends\"}`: a cable between boards (or to free ends).",
    ),
    (
        "system.updateCable",
        "`system.updateCable {\"doc\", \"id\", \"name\"?, \"part\"?, \"length\"?, \"ends\"?, \"wires\"?}`: changes a cable (ends and wires are replaced as given).",
    ),
    (
        "system.removeCable",
        "`system.removeCable {\"doc\", \"id\"}`: removes a cable.",
    ),
    (
        "system.wireCable",
        "`system.wireCable {\"doc\", \"cable\", \"from\", \"to\", \"color\"?, \"gauge\"?}` → `{\"wires\"}`: one wire per pin of the first end's connector to the same pin of the other end (replaces the cable's wires).",
    ),
    (
        "system.check",
        "`system.check {\"doc\"}` → `{findings, connections: [{id, kind, name, pairs: [{a, aNet, b, bNet, wire?, status}]}], errors, warnings}`: the connection check across the boards — different signals on mating pins (system-mismatch, also swapped pairs), supplies meeting signals or other supplies (system-power), signals meeting unconnected pins (system-missing), pin counts and pins without a partner (system-pins), missing boards and connectors (system-connector) and cable wires (system-cable).",
    ),
    (
        "system.exclude",
        "`system.exclude {\"doc\", \"keys\", \"excluded\"}`: accepts findings of the system check (or reports them again).",
    ),
    (
        "system.setAliases",
        "`system.setAliases {\"doc\", \"aliases\": [[\"SDA\", \"I2C_SDA\"]]}`: signal names that count as the same across boards.",
    ),
    (
        "system.counterparts",
        "`system.counterparts {\"doc\", \"board\", \"net\"}` → `{\"counterparts\": [{board, boardName, local, designator, pin, net?}]}`: the pins on other boards a signal reaches through connections and cables.",
    ),
    (
        "system.renameSignal",
        "`system.renameSignal {\"doc\", \"board\", \"net\", \"to\"}` → `{\"renamed\", \"others\"}`: renames a signal on every board of this project it reaches (board nets and schematic labels, one undo step); `others` lists boards of other projects to rename there.",
    ),
    (
        "board3d.scene",
        "`board3d.scene {\"doc\", \"inner\"?, \"known\"?}` builds the 3D board of a board document: the laminate (outline minus holes), the copper, solder mask, silkscreen and paste of each side, the plated walls of holes and, with `inner: true`, the inner copper layers. The reply:",
    ),
    (
        "design.arrange",
        "{\"designators\"?, \"ids\"?, \"gap\"? (mm, default 2), \"board\"?}. Puts footprints in rows inside the board outline (default: those not on the board): connected parts next to each other, around the parts already on the board; reply `{\"placed\", \"noRoom\"}`.",
    ),
    (
        "design.board",
        "{\"board\"?}. The board: outline (mm), copper layers, footprints with position (mm), rotation (degrees), side and whether they are on the board, track and via counts, unrouted connections.",
    ),
    (
        "design.components",
        "The parts of the schematic by designator: value, symbol, footprint, sheet, properties, flags and every pin with its number, name and net. No ids.",
    ),
    (
        "design.connect",
        "{\"net\", \"pins\": [\"R1.2\", \"U1.VCC\"], \"style\"?: \"auto\" | \"label\" | \"global\" | \"power\"}. Connects pins (by number or name) to a net with a short wire and a label (global when the net spans sheets) or a power port. Pins on the net already are skipped; pins on another named net fail.",
    ),
    (
        "design.footprint",
        "{\"name\"}. Makes sure a footprint is in the project library: as it is, from a footprint wizard preset (design.presets) or from the base library. Returns its name.",
    ),
    (
        "design.nets",
        "The nets with their name and their pins as designator.pin (for example R1.2). Local nets carry the sheet path (/LED_A).",
    ),
    (
        "design.noConnect",
        "{\"pins\": [\"U1.7\"]}. Puts no-connect flags on pins that stay open on purpose.",
    ),
    (
        "design.place",
        "{\"symbol\" | \"component\", \"designator\"?, \"value\"?, \"footprint\"?, \"sheet\"?, \"at\"?: [x, y] mm, \"rotation\"? (degrees), \"mirror\"?, \"unit\"?}. Places a symbol; a symbol missing in the project is taken from the base library (Device:R), a footprint may be a wizard preset (0805, SOIC-8). Without \"at\", a free place on the sheet. Returns designator, value, footprint, at and pins.",
    ),
    (
        "design.placeFootprint",
        "{\"designator\", \"at\": [x, y] mm, \"rotation\"? (degrees), \"side\"?: \"top\" | \"bottom\", \"board\"?}. Puts a footprint at an exact place.",
    ),
    (
        "design.presets",
        "The names of the footprint wizard presets usable as footprints (0402 … 2512, SOIC-8, TSSOP-20, QFN-32 5x5, pin headers, …).",
    ),
    (
        "design.route",
        "{\"nets\"?, \"layers\"?: [\"top\", \"bottom\"], \"width\"? (mm), \"board\"?}. Routes the unrouted connections one by one with the walkaround router (45° bends, one layer per connection, no vias). One undo step. Returns routed, failed and unrouted.",
    ),
    (
        "design.set",
        "{\"designator\", \"value\"?, \"footprint\"?, \"rename\"?, \"properties\"?: {key: text}, \"flags\"?: {\"dnp\"?, \"excludeFromBom\"?, \"excludeFromBoard\"?}}. Changes a part on every sheet (all units); an empty property text removes it, an empty footprint takes it away.",
    ),
    (
        "design.gates",
        "{\"designator\"? | \"footprint\"? (board id), \"board\"?} → {\"designator\", \"units\", \"swappable\": [{\"units\": [1, 2], \"names\": [\"A\", \"B\"]}]}: the pairs of placed units with equal pins, which can swap.",
    ),
    (
        "design.swapGates",
        "{\"designator\"? | \"footprint\"?, \"units\": [1, 2], \"board\"?}. Swaps two equal units: in the schematic the placed units swap their unit numbers, on the board the pads take each other's nets (with the link and net names the update would bring), one undo step (`swap-gates`).",
    ),
    (
        "design.swapPins",
        "{\"designator\"? | \"footprint\"?, \"pins\": [\"1\", \"2\"] | \"padIndexes\": [0, 1], \"board\"?}. Swaps the nets of two pins: on the board the pads, in the schematic the labels, power ports and no-connect flags at the two pin ends (turned with the pins), one undo step (`swap-pins`). A pin with a wire at its end is refused (give it a net label).",
    ),
    (
        "design.setMany",
        "{\"parts\": [design.set parameters, …]}. Changes several parts in one undo step (`edit-parts`), as the parts table does.",
    ),
    (
        "design.updateBoard",
        "{\"board\"?}. Applies every change of the schematic to the board (new footprints below the board, nets, values, removed parts). Returns the changes.",
    ),
    (
        "document.add",
        "`{\"kind\": \"schematic\", \"name\": \"Power Supply\", \"parent\": \"…\"}`. Adds an empty document. With `parent` (a schematic), a sheet symbol for the new sheet is placed on the parent: at `at` (its top-left corner) with `size`, or in the next free slot of a 6-column grid if they are missing. Returns `id` and `path`.",
    ),
    (
        "document.get",
        "`{\"doc\": \"…\"}`. Returns the complete document, as in its file, plus `path`.",
    ),
    (
        "document.similar",
        "`{\"doc\", \"id\"}` → `{\"type\", \"fields\"}`: the properties the object can be compared by (`key`, `value`, `length` for lengths in nm, `text` for the name of a net). `{\"doc\", \"id\", \"keys\": [\"layer\", \"width\"]}` → `{\"type\", \"ids\"}`: every object of the same type whose fields are equal to the object's (the object itself included).",
    ),
    (
        "document.object",
        "`{\"doc\": \"…\", \"id\": \"…\"}`. One object of a document, with its `type`, in the same form as `edit.apply` takes it. Unknown objects fail with `notFound`.",
    ),
    (
        "document.properties",
        "`document.properties` returns the editable properties of a document (`name`, `page` and `titleBlock` of a sheet, `stackup` and `origin` of a board, the whole content of rules and output jobs) plus `docKind` and `path`. `document.setProperties` changes them with a JSON merge patch:",
    ),
    (
        "document.remove",
        "`{\"doc\": \"…\"}`. Removes the document and the sheet symbols that place it; the file is deleted on the next save. One undo step.",
    ),
    (
        "document.rename",
        "`{\"doc\": \"…\", \"name\": \"…\"}`. One undo step.",
    ),
    (
        "document.setProperties",
        "`document.properties` returns the editable properties of a document (`name`, `page` and `titleBlock` of a sheet, `stackup` and `origin` of a board, the whole content of rules and output jobs) plus `docKind` and `path`. `document.setProperties` changes them with a JSON merge patch:",
    ),
    (
        "edit.apply",
        "Applies a list of changes as one transaction: either all succeed or nothing changes.",
    ),
    (
        "edit.history",
        "Returns `state` (the history state), `undo` and `redo` (labels, next step first) and `bytes` (memory used by the history).",
    ),
    (
        "edit.redo",
        "Undo or redo one transaction. Result: `applied` (`false` if there was nothing to undo/redo), `label` and `history`.",
    ),
    (
        "edit.undo",
        "Undo or redo one transaction. Result: `applied` (`false` if there was nothing to undo/redo), `label` and `history`.",
    ),
    (
        "engine.info",
        "Information about the engine build: name, version, operating system, architecture, threads, debug or release.",
    ),
    (
        "engine.methods",
        "Returns the names of all methods, sorted alphabetically.",
    ),
    (
        "engine.ping",
        "Returns `{\"pong\": true, \"echo\": <params>}`.",
    ),
    (
        "gerber.scene",
        "`gerber.scene {\"paths\", \"name\"?, \"encoding\"?}` reads Gerber and Excellon files (absolute, or relative to the project folder) and returns a scene like `view.scene`, one layer per file, plus `\"files\": [{\"file\", \"function\"}]` (the X2 file function, or one guessed from the extension) and `\"problems\":",
    ),
    (
        "import.archive",
        "Imports the download as one undoable step (`Import part download`): the symbols and footprints the library does not have yet, the used 3D models copied into the project folder. Returns `{\"symbols\", \"footprints\", \"models\", \"replaced\", \"skipped\", \"nickname\", \"problems\", \"history\"}`.",
    ),
    (
        "import.archivePreview",
        "Reads a part download of an online part library without changing anything. Works without an open project. The reply:",
    ),
    (
        "import.gerber",
        "`{\"files\": [{\"id\", \"role\"}], \"path\", \"name\", \"names\"?}`. Builds an editable board from Gerber, drill and IPC-D-356 files (ids and roles as from `import.gerberProbe`) in a new project, opens it and returns `{\"project\", \"summary\", \"reportFile\"}`: the snapshot, what the board holds (`layers`, `tracks`, `vias`, `pads`, `parts`, `loosePads`, `zones`, `nets`, `namedNets`, `drawings`, `holes`, `shift`, `notes` with `code` and `args`) and the Markdown report (`gerber-import-report.md`). No project may be open.",
    ),
    (
        "import.gerberProbe",
        "`{\"paths\": [\"…\"]}`. The files of the chosen files, folders and ZIP archives with the role each one probably has (from the X2 file function, the file name or the content): `{\"files\": [{\"id\", \"name\", \"kind\", \"function\"?, \"role\", \"size\"}], \"roles\", \"name\"}`. Roles: `cu.top`, `cu.in1`…, `cu.bottom`, `mask.top|bottom`, `paste.top|bottom`, `silk.top|bottom`, `outline`, `drill`, `netlist`, `ignore`. No project needed.",
    ),
    (
        "import.kicad",
        "Imports the KiCad project into a new project, opens it and returns `{\"project\", \"report\", \"reportFile\"}`: the project snapshot, the import report and the path of the Markdown report inside the project (`kicad-import-report.md`). No project may be open.",
    ),
    (
        "import.kicadProbe",
        "`{\"source\": \"…\"}`. Checks a KiCad project without importing it: the `.kicad_pro` file, its schematic or board, or a folder with exactly one KiCad project. Returns `{\"name\", \"folder\", \"project\", \"schematic\", \"board\"}` (the last three tell which files exist). Fails with `invalidParams` if `source` is not a KiCad project.",
    ),
    (
        "import.library",
        "Adds the symbols and footprints that the library does not have yet, as one undoable step (`Import library`). Returns `{\"symbols\", \"footprints\", \"report\", \"history\"}`: the numbers added, a report (with `already-in-library` for skipped names) and the history state.",
    ),
    ("import.netlist", "Returns:"),
    (
        "libedit.check",
        "`{\"doc\", \"kind\"?, \"name\"?}`. The library checks of a whole library, one kind or one item: `[{\"kind\", \"name\", \"findings\"}]` for the items with findings. A finding has `code`, `severity` (`error`, `warning`, `info`), `message` (English), `args` (for translations) and `target` (`{\"kind\":",
    ),
    (
        "libedit.create",
        "`{\"doc\", \"kind\", \"name\", \"copyOf\"?, \"def\"?, \"wizard\"?, \"pins\"?}` (`create-library-item`). An empty item, a copy of another item of the library (`copyOf`), a given definition (`def`), a footprint from a wizard (see `libedit.wizard`) or a symbol drawn as a box around `pins` (`[{\"number\", \"name\"?, \"kind\"?}]`: supply pins on top, ground and unconnected pins at the bottom, inputs left, outputs right, groups such as `PA0`…`PA7` together; more than 64 pins become units). Returns `{\"name\"}`; a name in use fails with `conflict`.",
    ),
    (
        "libedit.delete",
        "`{\"doc\", \"kind\", \"name\", \"force\"?}` (`delete-library-item`). An item in use fails with `conflict` unless `force` is set. Returns `{\"usage\"}`.",
    ),
    (
        "libedit.footprint",
        "`{\"doc\", \"name\", \"edit\"}` (`edit-footprint`). One edit of a footprint; returns `{\"select\"}`. Besides `move`, `duplicate`, `delete`, `orient`, `addGraphic`, `addText`, `updateGraphic`, `updateText` and `renumber` (pads), which work as for symbols:",
    ),
    (
        "libedit.item",
        "`{\"doc\", \"kind\", \"name\"}`. `{\"def\", \"usage\", \"findings\"}`: the definition in the file format, where it is used (`{\"placed\", \"board\", \"symbols\", \"components\"}`) and the check findings (see `libedit.check`).",
    ),
    (
        "libedit.list",
        "`{\"doc\"}`. The items of a library: `{\"name\", \"symbols\", \"footprints\", \"components\"}`, each sorted by name, with `name`, `description` and `checks` (`{\"errors\", \"warnings\", \"infos\"}`); symbols also `units`, `pins`, `alternate` and `power`, footprints `pads` and `models`, components `symbol`, `footprint` and `mpn`.",
    ),
    (
        "libedit.presets",
        "`libedit.presets` returns the wizard presets: `[{\"name\", \"wizard\"}]`. `libedit.wizard` (`{\"wizard\", \"name\"?}`) computes a footprint without adding it: `{\"name\", \"def\", \"findings\"}`, with the suggested name unless `name` is given. A wizard is one of:",
    ),
    (
        "libedit.rename",
        "`{\"doc\", \"kind\", \"name\", \"new\"}` (`rename-library-item`). Renames the item and every reference: placed symbols, board footprints, default footprints of symbols, symbols and footprints of components. Returns `{\"name\", \"changes\"}`.",
    ),
    (
        "libedit.setProps",
        "`{\"doc\", \"kind\", \"name\", \"props\"}` (`edit-library-item`). Changes the item's own properties as a JSON merge patch: `{\"description\": \"…\", \"pinText\": {\"hideNumbers\": true}, \"properties\": {\"Tolerance\": \"1%\", \"Old\": null}}`.",
    ),
    (
        "libedit.symbol",
        "`{\"doc\", \"name\", \"body\"?: {\"unit\", \"alternate\"}, \"edit\"}` (`edit-symbol`). One edit of a symbol body (default: unit 1, normal). Returns `{\"body\", \"select\"}`: the body to show afterwards (a new unit, the alternate body) and the items to select (`[{\"kind\": \"pin\", \"index\": 3}]`). Edits (`op`):",
    ),
    (
        "libedit.wizard",
        "`libedit.presets` returns the wizard presets: `[{\"name\", \"wizard\"}]`. `libedit.wizard` (`{\"wizard\", \"name\"?}`) computes a footprint without adding it: `{\"name\", \"def\", \"findings\"}`, with the suggested name unless `name` is given. A wizard is one of:",
    ),
    (
        "library.add",
        "`{\"ids\": [42, 43], \"doc\": \"…\", \"footprints\": true}`. Copies symbols and footprints into a library of the open project (default: the first one), as one undoable step (`add-from-library`). With `footprints` (default), the default footprints of the symbols are copied too, if the base library has them.",
    ),
    (
        "library.addPart",
        "`{\"symbol\": 42, \"footprint\": 77, \"doc\": \"…\"}`. Copies a part of the catalog into a project library (default: the first one): the symbol, the chosen footprint (default: the symbol's own) and a component tying them together (named after the footprint, `R_0603_1608Metric`, or `Conn_01x04_PinHeader_1x04_P2.54mm_Vertical`), as one undoable step (`add-from-library`). Returns `{\"component\", \"symbol\", \"added\", \"history\"}`; placing the component puts the part with its package on the sheet.",
    ),
    (
        "library.build",
        "A background build returns `{\"started\": true}` at once and reports through events (see below); searches keep using the old index until the new one is ready. With `wait`, the result is `{\"status\", \"problems\"}`. Review decisions are kept.",
    ),
    (
        "library.categories",
        "The part catalog's categories in the order of the tree, with the number of parts in each and below it: `[{\"path\": \"passive/resistor\", \"count\": 105}]`. Paths: `passive`, `discrete`, `ic` (with `ic/mcu/<vendor>`), `rf`, `connector`, `electromechanical`, `module`, `mechanical`, `other` and their children. Power symbols and simulation sources are no parts.",
    ),
    (
        "library.decide",
        "`{\"key\": \"…\", \"decision\": \"merge\", \"canonical\": 42}`. Records a review decision (also in `decisions.json`) and returns the group. `canonical` sets the shown entry. Emits a `changed` event.",
    ),
    (
        "library.detect",
        "Lists KiCad installations of this computer with libraries: `[{\"path\", \"symbols\", \"footprints\", \"models\"}]`.",
    ),
    (
        "library.facets",
        "`{\"kind\": \"footprint\"}`. The libraries of a kind with their number of visible entries: `[{\"library\", \"count\"}]`.",
    ),
    (
        "library.get",
        "`{\"id\": 42}`. Everything about an entry: the search fields plus `keywords`, `mpn`, `manufacturer`, `datasheet`, `params`, `units`, `size` (mm), `model` (the model key of a footprint, `Library/Name`), `modelId`, `file`, `sourceFile` (the STEP file on this computer, if known), `mesh` (the GLB content hash of a model), `a…",
    ),
    (
        "library.groups",
        "Returns `{\"total\", \"groups\"}`; each group has `key`, `kind`, `class`, `reason`, `decision`, `canonical` (the id of the shown entry) and `members` (`id`, `name`), best first.",
    ),
    (
        "library.install",
        "`{\"file\": \"…\", \"release\": \"library-…\", \"remove\": true}`. Installs a pack (see Building the base library). `release` is stored with an index pack; `remove` deletes the pack afterwards. Returns `{\"installed\": {\"index\", \"meshes\"}, \"status\"}` and emits `changed`.",
    ),
    (
        "library.mesh",
        "`{\"hash\": \"…\"}`. Where the GLB file of a mesh hash is cached: `{\"path\", \"exists\"}`.",
    ),
    (
        "library.model",
        "`{\"path\": \"${KICAD9_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8….step\"}`. The base library entry of a footprint's 3D model path:",
    ),
    (
        "library.open",
        "`{\"dir\": \"…\"}`. Uses another library folder (closes the current index).",
    ),
    (
        "library.packages",
        "`{\"id\": 42}` (a symbol). The packages of the part: `{\"fixed\", \"packages\"}`. A symbol that names its footprint has just that one (`fixed: true`). A basic part (resistor, capacitor, LED, pin header …) lists the footprints its KiCad footprint filters allow with as many pads as it has pins, the common ones first (`recommended`). Each package: `id` (0 if the library lacks it), `library`, `name`, `pads`, `mounting`, `model` (has a 3D model), `recommended`.",
    ),
    (
        "library.quickPart",
        "`{\"symbol\": \"R\", \"value\": \"10k\", \"package\": \"0603\", \"doc\"?}`. A basic part without the base library: the starter symbol (`R`, `C`, `C_Polarized`, `L`, `D`, `LED`), the package from a footprint wizard preset (see `design.presets`) and a component `R_10k_0603` with the value, in a project library (default: the first one), as one undoable step (`add-from-library`). Parts that exist are reused. Returns `{\"component\", \"symbol\", \"footprint\", \"added\", \"history\"}`.",
    ),
    (
        "library.preview",
        "`{\"id\": 42, \"unit\": 1, \"plain\"?: true}`. The 2D scene of a symbol (one unit) or footprint, in the same form as `view.scene` (the desktop app receives the buffer separately); `plain` leaves out the texts of a footprint. 3D models have no 2D preview (`invalidParams`).",
    ),
    (
        "library.report",
        "`{\"format\": \"markdown\"}` or JSON (default). The deduplication report as a string.",
    ),
    (
        "library.search",
        "`{\"text\", \"kind\", \"libraries\", \"category\", \"mounting\", \"withModel\", \"offset\", \"limit\"}`; `category` keeps the symbols of a part category and below it (`ic/mcu/ST`). Returns `{\"total\", \"items\", \"elapsedMs\"}`. Each item: `id`, `kind`, `library`, `name`, `description`, `value`, `package`, `pins`, `mounting`, `mergedInto` (the id of the entry it is merged into, or `null`) and `groups` (the number of duplicate groups it belongs to).",
    ),
    (
        "library.status",
        "Returns `{\"dir\", \"installed\", \"building\", \"status\"}`. `building` is `{\"stage\", \"done\", \"total\"}` while a build runs (stages `symbols`, `footprints`, `models`, `index`), else `null`. `status` describes the index:",
    ),
    (
        "outputs.applyPreset",
        "`outputs.applyPreset {\"job\", \"preset\"}` (`output-preset`) replaces the outputs of a job with the outputs of a preset.",
    ),
    (
        "outputs.bom",
        "`outputs.bom {\"source\"?, \"options\"?}` → `{\"headers\", \"rows\", \"parts\", \"fields\"}`: the bill of materials for the given BOM options (columns, grouping, …) without writing a file — the preview of the editor. `fields` lists the fields that columns can show.",
    ),
    (
        "outputs.create",
        "`outputs.create {\"name\", \"preset\"?}` (`add-output-job`) adds an output job with the outputs of a preset (default `generic`) → `{\"id\"}`.",
    ),
    (
        "outputs.files",
        "`outputs.files {\"job\"}` → `{\"directory\", \"files\"}`: the Gerber and drill files in the job's output folder (absolute paths), for the Gerber viewer.",
    ),
    (
        "outputs.presets",
        "Lists the presets for board makers: `[{\"id\", \"name\", \"description\", \"outputs\": [[name, kind, options], ...]}]`. Works without an open project.",
    ),
    (
        "outputs.run",
        "`outputs.run {\"job\", \"outputs\"?, \"labels\"?}` generates the outputs of a job (or only the listed output ids) and writes them into the job's folder inside the project. `labels` translates the title block of schematic prints, as in `view.scene`. The reply:",
    ),
    (
        "pcb.addTracks",
        "`{\"doc\", \"net\", \"width\", \"segments\": [{\"layer\", \"points\", \"width\"?}], \"vias\": [{\"at\", \"diameter\", \"drill\", \"from\"?, \"to\"?, \"micro\"?}], \"pair\"?: {\"net\", \"segments\"}}` (`route`): puts routed tracks and vias into the board as one step. Vias go through the board unless `from`/`to` name their first and last layer; `mode: \"shove\"` pushes the tracks of other nets aside in the same step; `pair` adds the tracks of the other net of a differential pair in the same step, `bus` (`[{\"net\", \"segments\"}]`) the other tracks of a bus; `arcRadius` rounds the corners of the route (segments that run into each other on one layer count as one path) with arcs of that radius where the rules leave room.",
    ),
    (
        "pcb.applyPreset",
        "`pcb.presets` lists the board presets. `pcb.applyPreset {\"doc\", \"preset\": \"standard-4l\"}` (`board-preset`) sets the stack-up of the board and the minimums and `Default` class of the rules.",
    ),
    (
        "pcb.autoroute",
        "`{\"doc\", \"nets\"?: [names], \"layers\"?, \"vias\"?, \"corners\"?, \"passes\"?, \"ripup\"?, \"width\"?, \"wait\"?}` → `{\"job\"}`: starts the built-in autorouter on a copy of the board in the background: every unrouted connection (of `nets`, default all) with 45° bends (`corners: \"90\"` allows right angles) on `layers` (default all) and through vias (`vias: false`: none), the sizes from the design rules (`width` for every net), up to `passes` rip-up passes (default 6); `ripup` takes the unlocked routing of the nets out first. Locked tracks stay. With `wait` it runs in the call and applies the result at once (`auto-route`), replying the summary of `pcb.autorouteStatus`.",
    ),
    (
        "pcb.autorouteApply",
        "`{\"job\"}` (`auto-route`): puts the result of a finished run into the board as one step (`select`: the new tracks and vias); fails when the board changed meanwhile.",
    ),
    (
        "pcb.autorouteCancel",
        "`{\"job\"}`: stops a run; what it routed so far can still be applied.",
    ),
    (
        "pcb.autorouteDiscard",
        "`{\"job\"}`: stops a run and forgets its result.",
    ),
    (
        "pcb.autorouteStatus",
        "`{\"job\"}` → `{\"state\": \"running\" | \"done\", \"progress\": {\"pass\", \"passes\", \"routed\", \"total\"}, \"seconds\", \"result\"?}`: how far a run is; when it is done `result` holds `routed`, `total`, `failed` (`[{\"net\", \"from\", \"to\"}]`), `nets` (connections routed per net), `tracks`, `vias`, `removed`, `passes`, `cancelled` and the grid pitch.",
    ),
    (
        "pcb.backApply",
        "The same for back annotation: `setDesignator`, `setValue` and `setFootprint` changes from the board to the schematic (`update-schematic`).",
    ),
    (
        "pcb.backPreview",
        "The same for back annotation: `setDesignator`, `setValue` and `setFootprint` changes from the board to the schematic (`update-schematic`).",
    ),
    (
        "pcb.channels",
        "`{\"doc\"}` → `[{\"sheet\", \"name\", \"instances\": [{\"key\", \"name\", \"parts\", \"designators\"}]}]`: the channels of the board: every schematic sheet used more than once, with the footprints of each use.",
    ),
    (
        "pcb.copy",
        "`{\"doc\", \"ids\"}` → `{\"objects\"}`: the board objects to paste later (a pad stands for its footprint).",
    ),
    (
        "pcb.paste",
        "`{\"doc\", \"objects\", \"offset\"?: [x, y] (nm)}` (`paste`) → `{\"select\", \"changes\"}`: inserts copied board objects with new ids, moved by `offset`. Footprints get the next free designator of their prefix, no link to the schematic and unconnected pads; tracks, vias and zones keep their nets (zones are poured by the next fill).",
    ),
    (
        "pcb.copyChannel",
        "`{\"doc\", \"sheet\", \"from\", \"to\"?, \"routing\"?, \"apply\"?}` (`copy-channel`) → `{\"moved\", \"removed\", \"tracks\", \"vias\", \"skipped\"}`: copies the layout of one use of a repeated sheet (instance key `from`) to the others (`to`, all by default): every part goes where the same part of the source is, moved by the offset between the channels; with `routing` (default) the source's tracks and vias are copied with the target's nets and replace the target's routing between its parts. Without `apply` only the counts.",
    ),
    (
        "pcb.crossProbe",
        "`{\"doc\", \"symbols\"?: [\"…\"], \"footprints\"?: [\"…\"]}` → `{\"footprints\": [\"…\"], \"symbols\": [{\"doc\", \"id\"}]}`: the footprints of placed symbols and the placed symbols (with their sheets) of footprints.",
    ),
    (
        "pcb.drc",
        "`{\"doc\", \"region\"?: [x0, y0, x1, y1]}`. Runs the design rules check. With `region`, only the items in that area (grown by the largest clearance) are checked and the result is merged with the last report of the board; without, the whole board is checked. Returns:",
    ),
    (
        "pcb.dxfPreview",
        "`pcb.dxfPreview {\"path\", \"scale\"?}` → `{\"layers\", \"units\", \"count\", \"bounds\", \"skipped\"}`. `pcb.importDxf {\"doc\", \"path\", \"layer\", \"layers\"?, \"replace\"?, \"scale\"?, \"origin\"?, \"width\"?}` (`import-dxf`) imports the shapes of the chosen DXF layers onto a board layer (`outline`, `mech.1`, …); `scale` is nanometres per draw…",
    ),
    (
        "pcb.edit",
        "`{\"doc\", \"op\", …}`. Operations (label in brackets):",
    ),
    (
        "pcb.editPreview",
        "The same parameters as `pcb.edit`; changes nothing and returns the tracks the edit would leave: `{\"tracks\": [{layer, width, start, end}], \"hidden\": [ids]}` (`hidden`: the objects they replace or remove), for drawing a drag before it is applied.",
    ),
    (
        "pcb.exclude",
        "`{\"doc\", \"keys\": [\"…\"], \"excluded\"?: true}` (`drc-exclusions`). Accepts findings (or reports them again with `\"excluded\": false`). The keys are stored in the board.",
    ),
    (
        "pcb.exportSpecctra",
        "`{\"doc\"}` → `{\"file\", \"text\"}`: the board as a Specctra DSN file for an external autorouter such as Freerouting (layers, outline, keep-outs, parts with pads, nets with their net classes, existing routing; locked tracks are protected).",
    ),
    (
        "pcb.fillZones",
        "`{\"doc\", \"zones\"?: [\"…\"]}` (`fill-zones` / `unfill-zones`). Fills (or empties) all zones of the board, or the given ones. Returns `{\"zones\", \"areas\"}`: the number of changed zones and of filled areas.",
    ),
    (
        "pcb.gerberPreview",
        "`{\"doc\", \"paths\": [\"…\"]}` → `{\"files\": [{\"path\", \"name\", \"kind\": gerber | drill, \"function\", \"objects\", \"bounds\", \"layer\"}]}`: what Gerber and Excellon files hold, with a free user layer suggested for each.",
    ),
    (
        "pcb.addDimension",
        "`{\"doc\", \"kind\": aligned | horizontal | vertical | radial | diameter | leader, \"start\", \"end\", \"offset\"?, \"layer\"? (user.1), \"text\"?}` (`add-dimension`) → `{\"id\", \"select\"}`: a dimension or leader on the board. `offset` places the dimension line (aligned: to the left of start → end, horizontal: up, vertical: right; radius and diameter: beyond the circle); `text` may contain `{value}` and is the note of a leader.",
    ),
    (
        "pcb.addRoom",
        "`{\"doc\", \"name\", \"outline\": [[x, y], …]}` (`add-room`) → `{\"id\", \"select\"}`: a room, a named area for placing parts and for rules (`A.inRoom('name')`). Names are unique on a board; moving a room moves the unlocked parts inside it.",
    ),
    (
        "pcb.placeDesignators",
        "`{\"doc\", \"footprints\"?, \"dryRun\"?}` (`place-designators`) → `{\"placed\", \"noRoom\"}`: places the designators of the given parts (default: every part whose designator is hidden) on the silkscreen beside the part or inside a large one, upright or turned by 90°, never on a pad, a hole, a silkscreen line or text or the board edge, and shows them. `noRoom` names the parts without a free place.",
    ),
    (
        "pcb.placeInRoom",
        "`{\"doc\", \"room\", \"ids\", \"gap\"?}` (`place-in-room`) → `{\"placed\", \"noRoom\", \"select\"}`: packs the given footprints (unlocked ones, in designator order) in rows into the room, `gap` apart (1 mm); `noRoom` lists the designators that do not fit.",
    ),
    (
        "pcb.powerAnalysis",
        "`{\"doc\", \"net\", \"source\"?: {\"designator\", \"pad\"}, \"voltage\"?, \"loads\"?: [{\"designator\", \"pad\", \"current\"}], \"temperature\"?, \"plating\"?, \"cell\"?, \"rise\"?, \"limit\"?}` → `{\"loads\", \"current\", \"maxDrop\", \"maxDropPercent\", \"loss\", \"tracks\", \"vias\", \"overloaded\", \"spots\", \"missing\", \"layers\", \"scale\", …}`: the DC voltage drop of a supply net from its source pad to the loads (amperes, volts), over tracks, vias, through-hole pads and zone copper (cells of `cell` nm). Tracks and vias come with their current and the IPC-2152 limit for a `rise` of 10 K, the most loaded first; `spots` is the densest zone current per layer (A/mm); `layers` has an SVG picture of the drop per layer, coloured from its `min` to its `max` drop with `colors`. Missing settings come from the board's saved `power` entry of the net.",
    ),
    (
        "pcb.powerPads",
        "`{\"doc\", \"net\"}` → `{\"pads\": [{\"designator\", \"pad\", \"value\", \"footprint\", \"throughHole\"}], \"suggested\": {\"source\", \"voltage\"}, \"saved\"}`: the pads of a supply net for the power distribution analysis, a likely source (a connector, then a regulator), the voltage the net name says (`+3V3` → 3.3) and the saved setting of the net.",
    ),
    (
        "pcb.roomsFromSheets",
        "`{\"doc\", \"gap\"?}` (`rooms-from-sheets`) → `{\"rooms\": [{name, id, placed, noRoom}], \"select\"}`: one room per schematic sheet for the parts that are neither on the board nor in a room yet, in a row below the board, each with its parts packed inside; a room named like a sheet is used as it is.",
    ),
    (
        "pcb.addImage",
        "`{\"doc\", \"layer\", \"rows\": [\"#..#\" …], \"pixel\", \"center\": [x, y], \"invert\"?}` (`add-image`) → `{\"select\", \"shapes\", \"group\", \"width\", \"height\"}`: a black-and-white picture (rows from the top, `#`/`1` set, `.`/`0` clear) as filled polygons on a layer, one per region with holes joined by cuts, grouped. The app turns images and logos into rows.",
    ),
    (
        "pcb.addQrCode",
        "`{\"doc\", \"layer\", \"text\", \"size\", \"center\", \"ecc\"?: low | medium | quartile | high, \"invert\"?, \"quiet\"?}` (`add-qr-code`): a QR code of the text as filled polygons, `size` wide including `quiet` modules around it. `invert` draws the light modules and the quiet zone, so a silkscreen print reads as a dark code on a light ground.",
    ),
    (
        "pcb.qrCode",
        "`{\"text\", \"ecc\"?, \"invert\"?, \"quiet\"?}` → `{\"rows\", \"modules\"}`: the modules of a QR code as rows (`#` set, `.` clear) without changing the board, for a preview.",
    ),
    (
        "pcb.importDxf",
        "`pcb.dxfPreview {\"path\", \"scale\"?}` → `{\"layers\", \"units\", \"count\", \"bounds\", \"skipped\"}`. `pcb.importDxf {\"doc\", \"path\", \"layer\", \"layers\"?, \"replace\"?, \"scale\"?, \"origin\"?, \"width\"?}` (`import-dxf`) imports the shapes of the chosen DXF layers onto a board layer (`outline`, `mech.1`, …); `scale` is nanometres per draw…",
    ),
    (
        "pcb.impedance",
        "`{\"doc\", \"rules\"?}` → `{\"presets\", \"layers\", \"profiles\"}`: the interfaces of the beginner mode (USB, Ethernet, …), the structure of every copper layer (microstrip or stripline with its dielectric) and for every impedance profile its track width, gap and impedance on every layer (`manual` when set by hand). `rules` computes with rules that are still being edited (the props of `pcb.setRules`) instead of the saved ones.",
    ),
    (
        "pcb.impedanceCalc",
        "`{\"doc\", \"layer\", \"differential\"?, \"width\", \"gap\"?}` → `{\"impedance\", \"structure\"}`: the impedance of a track (or pair) of this width on a layer of the board.",
    ),
    (
        "pcb.importGerbers",
        "`{\"doc\", \"files\": [{\"path\", \"layer\"}], \"origin\"?, \"replace\"?}` (`import-gerber`) → `{\"shapes\", \"layers\"}`: draws Gerber and Excellon files as filled areas on board layers (a reference for tracing or comparing); `origin` moves the lower left corner of all files there.",
    ),
    (
        "pcb.importSession",
        "`{\"doc\", \"path\"}` (`import-session`) → `{\"tracks\", \"vias\", \"removedTracks\", \"removedVias\", \"unknownNets\", \"unknownLayers\"}`: reads an autorouter's Specctra session (SES); the routing of each net in it replaces the unlocked tracks and vias of that net, in one undo step.",
    ),
    (
        "pcb.nets",
        "`{\"doc\"}` → `{\"nets\"}`: every net of the board for the net inspector: `id`, `name`, `class` (its own or from the rules' patterns), `length` (routed, nm), `tracks`, `vias`, `pads` and `unrouted` (connections still missing).",
    ),
    (
        "pcb.lengths",
        "`{\"doc\"}` → `{\"nets\", \"pairs\", \"groups\"}`: the routed length of every net (its tracks; vias are not counted), the differential pairs with their skew and the class's `maxSkew`, and the length groups of the rules with their longest net and tolerance; `ok` tells whether a pair or group keeps its rule.",
    ),
    (
        "pcb.makers",
        "`pcb.makers` → `[{\"id\", \"name\", \"service\", \"url\", \"constraints\"}]`: what the standard service of common board makers (JLCPCB, PCBWay, AISLER, Eurocircuits, OSH Park) can manufacture, as minimums of the design rules. Apply them with `pcb.setRules`.",
    ),
    (
        "pcb.matchLengths",
        "`{\"doc\", \"spacing\"?, \"amplitude\"?, \"side\"?, \"apply\"?}` (`match-lengths`) → `{\"nets\": [{\"net\", \"name\", \"wanted\", \"gained\", \"reached\"}]}`: makes every net that breaks a length rule (a pair's skew, a group's tolerance) as long as its partner or the longest net of its group, with meanders on its longest straight tracks. Without `apply` only the preview (`tracks`, `hidden`).",
    ),
    (
        "pcb.pairs",
        "`{\"doc\"}` → `{\"pairs\": [{\"name\", \"positive\", \"negative\", \"skew\"}]}`: the differential pairs of the board, found by their net names (`USB_DP`/`USB_DN`, `TX+`/`TX-`, `CANH`/`CANL`), with the routed track length of each net and their difference in nm.",
    ),
    (
        "pcb.place",
        "`{\"doc\", \"footprint\": \"SOIC-8\", \"at\", \"rotation\"?, \"side\"?, \"designator\"?, \"value\"?}` (`place-footprint`). Places a footprint of the project libraries. Without a designator it gets the next free `X<n>`.",
    ),
    (
        "pcb.presets",
        "`pcb.presets` lists the board presets. `pcb.applyPreset {\"doc\", \"preset\": \"standard-4l\"}` (`board-preset`) sets the stack-up of the board and the minimums and `Default` class of the rules.",
    ),
    (
        "pcb.ratsnest",
        "`{\"doc\"}` → `{\"airwires\": [...], \"unrouted\": 3}`: the unrouted connections without running the checks.",
    ),
    (
        "pcb.fanout",
        "`{\"doc\", \"footprints\", \"style\"?: \"auto\" | \"dogBone\" | \"viaInPad\", \"via\"?: \"through\" | \"micro\", \"diameter\"?, \"drill\"?, \"width\"?, \"thermal\"?, \"apply\"?}` (`fanout`) → `{\"parts\", \"skipped\", \"reasons\", \"tracks\", \"vias\"}`: a short track and a via at every pad of the parts (BGA grids: dog-bones diagonally out of every quarter; rows along the edges like QFN: outwards, staggered where the vias do not fit side by side; `viaInPad`: filled and capped vias in the pads; `auto`: a dog-bone where it fits, the pad otherwise; ids that are no footprint are left out). Sizes default to the design rules of each net; `thermal` (default on) puts a grid of vias into an exposed pad. Pads without a net, nets with one pad, connected and through-hole pads are skipped (`reasons`). Without `apply` only the preview (`preview`: `tracks`, `vias`).",
    ),
    (
        "pcb.roundCorners",
        "`{\"doc\", \"ids\", \"scope\"?: \"selection\" | \"nets\" | \"board\", \"radius\"?, \"sharpen\"?, \"apply\"?}` (`round-corners` / `sharpen-corners`) → `{\"rounded\", \"reduced\", \"kept\", \"sharpened\", \"removed\", \"added\"}`: rounds the corners of straight, unlocked tracks with tangent arcs of `radius` (smaller where the segments are short or other copper is close; `kept`: no arc keeps the rules); tracks join into one path where two of the same net, layer and width meet with no other track, via or pad there. `sharpen` turns arcs back into corners. `scope` takes the tracks `ids`, every track of their nets or the whole board. Without `apply` only the preview (`tracks`, `hidden`).",
    ),
    (
        "pcb.route",
        "`{\"doc\", \"layer\", \"net\", \"width\", \"start\", \"target\", \"corners\"?, \"previous\"?, \"via\"?, \"viaLayers\"?, \"mode\"?, \"fixed\"?, \"vias\"?, \"arcRadius\"?, \"lead\"?}` → `{\"points\", \"reached\", \"viaFits\"?, \"shove\"?, \"drawn\"?}`: the path from `start` towards `target` around other nets, or with `mode: \"shove\"` the direct path and the tracks it pushes aside; with `arcRadius` also the path with its corners rounded (`drawn`, points along the arcs; `lead`: the fixed points on this layer before `start`, whose last corner is rounded too); changes nothing.",
    ),
    (
        "pcb.routeBus",
        "`{\"doc\", \"layer\", \"members\": [{\"net\", \"start\"}], \"width\", \"spacing\"?, \"centre\"?, \"target\", \"diagonalFirst\"?, \"corners\"?}` → `{\"centre\", \"tracks\", \"reached\", \"landed\", \"spacing\"}`: two or more tracks routed together from their starts (and the centre line fixed so far) towards `target`, side by side at `spacing` (edge to edge; default: the largest clearance between their nets), running straight out of a row of pads until they can turn onto their lanes, in the order of their starts so they never cross; each joins its lane at 45°. A target on a pad of one of the nets ends every track on the nearest pad of its net there (`landed`); changes nothing. Put the result in with `pcb.addTracks` and `bus`.",
    ),
    (
        "pcb.routePair",
        "`{\"doc\", \"layer\", \"net\", \"partner\", \"width\", \"gap\", \"start\", \"partnerStart\", \"centre\"?, \"target\", \"diagonalFirst\"?, \"corners\"?}` → `{\"centre\", \"points\", \"partner\", \"reached\", \"landed\"}`: a differential pair routed together from both starts (and the centre line fixed so far) towards `target`, with both tracks at `gap`; a target on a pad of either net ends both tracks on the pads there (`landed`); changes nothing.",
    ),
    (
        "pcb.routeStart",
        "`{\"doc\", \"at\", \"layer\", \"pair\"?}` → `{\"at\", \"net\", \"netName\", \"width\", \"viaDiameter\", \"viaDrill\", \"microViaDiameter\", \"microViaDrill\", \"viaTypes\", \"pairWidth\", \"pairGap\", \"profile\"?, \"impedance\"?, \"layerWidths\"?, \"clearance\", \"previous\", \"partner\"?}`: where a route that begins at `at` starts and the sizes and via types from the rules; with `pair` also the other net of its differential pair and where that begins (`partner`: `{\"net\", \"netName\", \"at\"}` or `null`).",
    ),
    (
        "pcb.rules",
        "`pcb.rules {\"doc\"?}` returns the project's design rules (`rules`: the properties of the rules document), the DRC checks with their default and current severity (`checks`), the nets of each net class on the board `doc` (`nets`) and syntax errors of custom rules (`errors`).",
    ),
    (
        "pcb.setRules",
        "`pcb.rules {\"doc\"?}` returns the project's design rules (`rules`: the properties of the rules document), the DRC checks with their default and current severity (`checks`), the nets of each net class on the board `doc` (`nets`) and syntax errors of custom rules (`errors`).",
    ),
    (
        "pcb.stitch",
        "`{\"doc\", \"zone\" | \"tracks\", \"net\"?, \"pitch\"?, \"diameter\"?, \"drill\"?, \"gap\"?, \"staggered\"?, \"remove\"?, \"apply\"?}` (`stitch-vias` / `remove-stitching`) → `{\"added\", \"removed\", \"vias\"}`: stitching vias: a grid of vias of a zone's net in its copper (where another layer has copper of the net too), or a via fence of `net` along both sides of tracks; only where they keep every clearance. `remove` removes the free vias (no track ends at them) of the net in the zone or along the tracks. Zones are filled again. Without `apply` only the positions.",
    ),
    (
        "pcb.syncApply",
        "`pcb.syncPreview {\"doc\"}` compares the schematic with the board and returns `{\"changes\", \"problems\"}`. Each change has an `index`, a `kind` (`addNet`, `renameNet`, `removeNet`, `addFootprint`, `removeFootprint`, `changeFootprint`, `setDesignator`, `setValue`, `link`, `setPadNet`), its fields and an English `description…",
    ),
    (
        "pcb.syncPreview",
        "`pcb.syncPreview {\"doc\"}` compares the schematic with the board and returns `{\"changes\", \"problems\"}`. Each change has an `index`, a `kind` (`addNet`, `renameNet`, `removeNet`, `addFootprint`, `removeFootprint`, `changeFootprint`, `setDesignator`, `setValue`, `link`, `setPadNet`), its fields and an English `description…",
    ),
    (
        "pcb.teardrops",
        "`{\"doc\", \"remove\"?, \"settings\"?}` (`teardrops` / `remove-teardrops`) → `{\"added\", \"removed\"}`: replaces the teardrops of the board (zones marked `teardrop`) by new ones at every end of a straight track in a pad or via of its net, filled at once; `remove` only removes them. `settings` (`pads`, `vias`, `lengthRatio`, `maxLength`, `widthRatio`, `maxWidth`, `curved`) are used and kept in the design rules; without them the rules' settings apply.",
    ),
    (
        "pcb.tuneLength",
        "`{\"doc\", \"track\", \"extra\" | \"length\", \"spacing\"?, \"amplitude\"?, \"side\"?: \"auto\" | \"left\" | \"right\", \"apply\"?}` (`tune-length`) → `{\"extra\", \"length\", \"reached\"}`: replaces a straight track by meanders with 45° corners that make its net `extra` longer (or `length` long). Without `apply` only the preview (`tracks`, `hidden`).",
    ),
    (
        "pcb.unfillZones",
        "`{\"doc\", \"zones\"?: [\"…\"]}` (`fill-zones` / `unfill-zones`). Fills (or empties) all zones of the board, or the given ones. Returns `{\"zones\", \"areas\"}`: the number of changed zones and of filled areas.",
    ),
    (
        "pcb.validateRule",
        "`pcb.rules {\"doc\"?}` returns the project's design rules (`rules`: the properties of the rules document), the DRC checks with their default and current severity (`checks`), the nets of each net class on the board `doc` (`nets`) and syntax errors of custom rules (`errors`).",
    ),
    (
        "pcb.viaFits",
        "`{\"doc\", \"net\"?, \"at\", \"diameter\", \"layers\"?: [first, last]}` → `{\"fits\"}`: whether a via of this diameter keeps the clearances at `at` on its layers (default: through the board).",
    ),
    (
        "pcb.widenTracks",
        "`{\"doc\", \"nets\"?, \"dryRun\"?}` (`widen-tracks`) → `{\"tracks\", \"length\", \"widened\", \"zones\"}`: makes every track narrower than the width of its net class (or custom rule) as wide as the clearance to other nets, the board edge, non-plated holes and keep-outs allows, up to that width, and fills the filled zones again. `nets`: name patterns; `dryRun`: only the list (`widened`: `track`, `from`, `to` in nm; `length` in nm).",
    ),
    (
        "project.archive",
        "`{\"path\": \"….zip\"}`. Writes a ZIP archive of the current state. Returns `path`, `files`, `bytes`.",
    ),
    (
        "project.close",
        "`{\"discard\": false}`. Closes the project. With unsaved changes this fails with `unsavedChanges` unless `discard` is `true`.",
    ),
    (
        "project.create",
        "Creates the project on disk, opens it and returns the project snapshot.",
    ),
    (
        "project.discardRecovery",
        "Restores or discards the unsaved work of a crashed session (see Undo, autosave and recovery). Both return the snapshot. `project.recover` fails with `conflict` (and changes nothing) if the journal no longer fits the saved files.",
    ),
    (
        "project.exportKicad",
        "`{\"path\"}` (an empty or new folder) → `{\"folder\", \"project\", \"files\", \"notes\"}`: writes the project as a KiCad project (KiCad 8 format: `.kicad_pro`, one `.kicad_sch` per sheet, the board, the project libraries and their tables); `notes` lists what KiCad cannot hold.",
    ),
    (
        "project.files",
        "Lists the files in the project folder: `path`, `size`, `category` (`manifest`, `document`, `generated`, `other`).",
    ),
    ("project.info", "Returns the snapshot of the open project."),
    (
        "project.open",
        "`{\"path\": \"…\"}` (folder or `.ewproj` file). Opens the project and returns the snapshot. If unsaved work from a crashed session exists, `recovery` describes it; call `project.recover` or `project.discardRecovery` before editing.",
    ),
    (
        "project.probe",
        "`{\"path\": \"…\"}`. A quick check without opening: `{\"exists\", \"valid\", \"name\", \"path\", \"manifestPath\", \"hasRecovery\"}`.",
    ),
    (
        "project.recover",
        "Restores or discards the unsaved work of a crashed session (see Undo, autosave and recovery). Both return the snapshot. `project.recover` fails with `conflict` (and changes nothing) if the journal no longer fits the saved files.",
    ),
    (
        "project.resolveText",
        "`{\"text\": \"${PROJECT_NAME} rev ${REVISION}\", \"doc\": \"…\"}` → `{\"text\": \"LED Blinker rev B\"}`. `doc` provides `SHEET_NAME` and `FILENAME`.",
    ),
    (
        "project.save",
        "`{\"all\": false}`. Writes changed files (every file with `all`), deletes files of removed documents and resets the autosave journal. Returns `written`, `deleted` (project-relative paths) and `history`.",
    ),
    (
        "project.saveAs",
        "`{\"path\": \"…\"}` (a new or empty folder outside the project). `saveAs` writes the project there and continues working in the new folder (returns the snapshot); `saveCopy` only writes a copy (returns its `manifestPath`). Other files of the project folder are copied too.",
    ),
    (
        "project.saveCopy",
        "`{\"path\": \"…\"}` (a new or empty folder outside the project). `saveAs` writes the project there and continues working in the new folder (returns the snapshot); `saveCopy` only writes a copy (returns its `manifestPath`). Other files of the project folder are copied too.",
    ),
    (
        "project.setProperties",
        "Changes project properties with a JSON merge patch: `name`, `revision`, `description`, `variables` (`null` removes a variable), `rootSchematic`, `settings` (`units`, `schematicGrid`, `boardGrid`). One undo step. Returns the history state.",
    ),
    (
        "project.templates",
        "Lists the templates: `id`, default `board` settings (`width`, `height`, `layers`, `thickness` in nanometres, or `null`), `fixedSize`, `example`.",
    ),
    (
        "project.validate",
        "`{\"path\": \"…\"}` checks a project folder without opening it; without `path` the open project is checked. Returns `issues` (`severity`, `code`, `message`, `path`, `object`, `params`), `errors`, `warnings`, `documents`, `objects`. `message` is English; `params` holds the values in it (for example `{\"name\":",
    ),
    (
        "schematic.add",
        "`{\"doc\", \"item\", \"at\", \"rotation\"?}` with `item` one of `{\"kind\": \"label\", \"label\": \"local\" | \"global\" | \"hierarchical\", \"text\"}`, `{\"kind\": \"powerPort\", \"net\", \"style\"?}`, `{\"kind\": \"noConnect\"}`, `{\"kind\": \"junction\"}` or `{\"kind\":",
    ),
    (
        "schematic.annotate",
        "`{\"sheet\"?, \"reset\"?, \"order\"?, \"bySheet\"?}` (`annotate`). Numbers the symbols whose designator ends in `?` (with `reset`: all of them) on all sheets or only on `sheet`, sheet by sheet in hierarchy order and by position (`order`: `rows` or `columns`), from 1 or (with `bySheet`) from the sheet number × 100 + 1.",
    ),
    (
        "schematic.bom",
        "`schematic.netlist` (`{\"format\": \"kicad\" | \"csv\"}`) and `schematic.bom` return `{\"text\"}`: a KiCad netlist (version E), a CSV netlist (`Net,Designator,Pin`) or the bill of materials as CSV. See Schematic exports.",
    ),
    (
        "schematic.components",
        "The components of the project libraries: name, symbol, footprint, value, manufacturer and part number (design.components lists the placed parts).",
    ),
    (
        "schematic.copy",
        "`schematic.copy` (`{\"doc\", \"ids\"}`) returns `{\"objects\"}`, the objects as stored. `schematic.paste` (`{\"doc\", \"objects\", \"offset\", \"annotate\"?}`, `paste`) inserts them on any sheet with new ids, moved by `offset`; symbols keep their designator if it is free and are numbered again otherwise (`annotate`, default `true`)…",
    ),
    ("schematic.delete", "`{\"doc\", \"ids\"}` (`delete`)."),
    (
        "schematic.dragInfo",
        "`{\"doc\", \"ids\"}`. What a drag of these objects drags along, for previews: `{\"wires\": [{\"id\", \"start\", \"end\", \"startMoves\", \"endMoves\"}], \"followers\": [ids]}`.",
    ),
    (
        "schematic.erc",
        "The electrical rules check of the whole project, with the settings of the rules document. Returns `{\"issues\", \"errors\", \"warnings\", \"nets\", \"pins\"}`; each issue has `code`, `severity` (`error` or `warning`), `message` (English), `args` (values for a translated message:",
    ),
    (
        "schematic.ercSettings",
        "`schematic.ercSettings` returns `{\"checks\": [{\"code\", \"default\", \"value\"}], \"kinds\", \"defaultMatrix\", \"matrix\", \"rules\"}`: the severity of every check, the pin types in matrix order and the 12 × 12 pin type matrix (`error`, `warning` or `ignore` per cell), with the defaults, and the rules document that stores them.",
    ),
    (
        "schematic.find",
        "`schematic.find` takes `{\"query\", \"matchCase\"?, \"wholeWord\"?, \"sheet\"?}` and returns `[{\"doc\", \"id\", \"field\", \"text\", \"at\"}]` with `field` one of `designator`, `value`, `footprint`, `property:<name>`, `label`, `power`, `text` and `sheet`. `schematic.replace` takes the same plus `\"with\"` and, optionally, `\"only\":",
    ),
    (
        "schematic.move",
        "`{\"doc\", \"ids\", \"delta\", \"drag\"?}` (`move`, `drag`). With `drag`, wires that end on a connection point of a moved object follow: horizontal and vertical wires stay straight and get a corner wire, others stretch; junctions, labels, power ports and flags on those points move along.",
    ),
    (
        "schematic.net",
        "`{\"doc\", \"id\"?, \"pin\"?: {\"symbol\", \"index\"}, \"at\"?}`. The net of a wire, label or other object, of a pin (its index in the unit's pin list) or of a point, and what belongs to it on each sheet: `{\"net\": \"/DIS\", \"sheets\": {\"<doc>\": {\"items\": [ids], \"pins\": [\"<symbol id>/pin/<n>\", \"<sheet id>/sheetPin/<n>\"]}}, \"places\":",
    ),
    (
        "schematic.netColors",
        "`{\"doc\"}` → `{\"nets\": [{\"name\", \"color\", \"items\"}]}`: the nets with a colour (project setting `netColors`, net name → `#rrggbb`) that run on this sheet, with their wires, junctions, labels and power ports there (ids), for drawing them in their colour.",
    ),
    (
        "schematic.netlist",
        "`schematic.netlist` (`{\"format\": \"kicad\" | \"csv\"}`) and `schematic.bom` return `{\"text\"}`: a KiCad netlist (version E), a CSV netlist (`Net,Designator,Pin`) or the bill of materials as CSV. See Schematic exports.",
    ),
    (
        "schematic.orient",
        "`{\"doc\", \"ids\", \"orientation\", \"center\"?}` with `orientation` `left` (counterclockwise), `right`, `horizontal` (mirror left to right) or `vertical` (top to bottom) (`rotate`, `mirror`). One object turns about its anchor, several about the centre of their anchors on the grid.",
    ),
    (
        "schematic.paste",
        "`schematic.copy` (`{\"doc\", \"ids\"}`) returns `{\"objects\"}`, the objects as stored. `schematic.paste` (`{\"doc\", \"objects\", \"offset\", \"annotate\"?}`, `paste`) inserts them on any sheet with new ids, moved by `offset`; symbols keep their designator if it is free and are numbered again otherwise (`annotate`, default `true`)…",
    ),
    (
        "schematic.place",
        "`{\"doc\", \"symbol\", \"at\", \"rotation\"?, \"mirror\"?, \"unit\"?, \"annotate\"?}`. Places a symbol (`place-symbol`). With `annotate`, it gets the next free designator of its prefix across the project; otherwise `R?`.",
    ),
    (
        "schematic.replace",
        "`schematic.find` takes `{\"query\", \"matchCase\"?, \"wholeWord\"?, \"sheet\"?}` and returns `[{\"doc\", \"id\", \"field\", \"text\", \"at\"}]` with `field` one of `designator`, `value`, `footprint`, `property:<name>`, `label`, `power`, `text` and `sheet`. `schematic.replace` takes the same plus `\"with\"` and, optionally, `\"only\":",
    ),
    (
        "schematic.setErcSettings",
        "`schematic.ercSettings` returns `{\"checks\": [{\"code\", \"default\", \"value\"}], \"kinds\", \"defaultMatrix\", \"matrix\", \"rules\"}`: the severity of every check, the pin types in matrix order and the 12 × 12 pin type matrix (`error`, `warning` or `ignore` per cell), with the defaults, and the rules document that stores them.",
    ),
    (
        "schematic.snapToGrid",
        "`{\"doc\", \"ids\"?}` (`snap-to-grid`). Moves wire ends, symbols, labels, junctions, flags, power ports, texts and sheet symbols of the sheet (or only `ids`) to the nearest grid point.",
    ),
    (
        "schematic.symbol",
        "`schematic.symbols` lists the symbols of the project libraries: `name`, `description`, `keywords`, `prefix`, `value`, `footprint`, `power`, `units`, `pins` and `library`, sorted by name. `schematic.symbol` (`{\"name\"}`) returns one symbol definition.",
    ),
    (
        "schematic.symbols",
        "`schematic.symbols` lists the symbols of the project libraries: `name`, `description`, `keywords`, `prefix`, `value`, `footprint`, `power`, `units`, `pins` and `library`, sorted by name. `schematic.symbol` (`{\"name\"}`) returns one symbol definition.",
    ),
    (
        "schematic.syncSheetPins",
        "`{\"doc\", \"id\", \"remove\"?}` (`sync-sheet-pins`). Gives the sheet symbol `id` a pin for every hierarchical label of its sheet that has none yet (down the left edge, growing the symbol if needed); with `remove`, also removes pins without a label.",
    ),
    (
        "schematic.wire",
        "`{\"doc\", \"points\": [[x, y], …], \"bus\"?}`. A wire (or bus) through the points (`draw-wire`). Repeated points are dropped and straight runs merged; inner corners count as connection points.",
    ),
    (
        "view.item",
        "`{\"doc\", \"kind\": \"symbol\" | \"footprint\", \"name\", \"unit\"?, \"alternate\"?, \"encoding\"?}`. The scene of the library editor: one body of a symbol (unit, 1-based, normal or alternate) or a footprint, in the same form as `view.scene`. Every pin, pad, graphic and text is an object of its own; its id encodes the item:",
    ),
    (
        "view.object",
        "`{\"doc\": \"…\", \"id\": \"…\", \"child\": {\"kind\": \"pad\", \"index\": 0}}` (`child` only for pads, footprint texts, pins, fields and sheet pins). Returns the properties shown in the inspector:",
    ),
    (
        "view.scene",
        "Returns everything the view draws for the document. The metadata is JSON; the primitives are one little-endian binary buffer (`data`). The desktop app receives the buffer as raw bytes instead of base64.",
    ),
];

/// The summary of a method.
#[must_use]
pub fn summary(method: &str) -> Option<&'static str> {
    SUMMARIES
        .iter()
        .find(|(name, _)| *name == method)
        .map(|(_, text)| *text)
}

/// `[{"name", "summary"}]` for every method, plus the reference address.
#[must_use]
pub fn methods() -> Value {
    let list: Vec<Value> = crate::rpc::METHODS
        .iter()
        .map(|name| json!({ "name": name, "summary": summary(name).unwrap_or("") }))
        .collect();
    json!({ "reference": REFERENCE, "methods": list })
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_method_has_a_summary() {
        for method in crate::rpc::METHODS {
            assert!(
                super::summary(method).is_some_and(|text| !text.is_empty()),
                "{method} has no summary"
            );
        }
        assert_eq!(super::SUMMARIES.len(), crate::rpc::METHODS.len());
    }
}
