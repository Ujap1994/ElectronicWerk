//! `ewerk mcp`: a Model Context Protocol server on standard input and
//! output, so AI agents (Claude, Cursor, VS Code, …) can design with
//! ElectronicWerk. JSON-RPC 2.0, one message per line.
//!
//! The tools wrap the engine's `design.*` methods and the checks; one tool
//! calls any engine method for everything else. The server keeps one
//! project open; changes are saved after every tool call unless the server
//! runs with `--no-autosave`.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use clap::Args;
use ew_core::Engine;
use serde_json::{Map, Value, json};

use crate::commands::Outcome;

/// Protocol versions this server speaks, newest first.
const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

#[derive(Debug, Args)]
pub struct McpArgs {
    /// Open this project at the start.
    #[arg(long)]
    pub project: Option<std::path::PathBuf>,
    /// Keep changes in memory until the `save_project` tool runs.
    #[arg(long)]
    pub no_autosave: bool,
}

const INSTRUCTIONS: &str = "ElectronicWerk designs circuit boards. Work in this order: \
open_project or create_project; place_part for every part (symbols from the project library \
or the base library, e.g. Device:R; footprints as names or wizard presets such as 0805 or \
SOIC-8, see list_footprint_presets); connect_pins to make nets (pins as R1.2 or U1.VCC); \
run_erc; update_board; arrange_footprints or place_footprint; route_board; run_drc; \
generate_outputs. Lengths are millimetres, angles degrees, y points up. Read list_parts and \
board_info to see the state. Changes are saved after each tool unless autosave is off. \
Parts that are in no library come from their PDF datasheet: datasheet_extract gives a draft \
(pins with pad numbers per package, packages with JEDEC dimensions in mm, each value with \
its page); check it against datasheet_text, correct it, then part_preview and part_generate. \
When the user works in the app's part generator, read and write their draft file with \
part_draft_read and part_draft_write. For the enclosure: add_mechanical places STEP files of \
the enclosure, panels and screws around the board (or make_enclosure makes a simple box), \
check_enclosure finds collisions and too small clearances of the board and its parts. Systems \
of several boards (stacked or joined by cables): system_info and system_check.";

/// A tool: name, title, description, input schema, read-only.
struct Tool {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    schema: Value,
    read_only: bool,
}

#[allow(clippy::needless_pass_by_value, reason = "called with json! literals")]
fn object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

fn board_property() -> Value {
    json!({"type": "string", "description": "Board name (default: the first board)"})
}

#[allow(clippy::too_many_lines, reason = "one entry per tool")]
fn tools() -> Vec<Tool> {
    let xy = json!({
        "type": "array",
        "items": {"type": "number"},
        "minItems": 2,
        "maxItems": 2,
        "description": "[x, y] in millimetres (y up)",
    });
    vec![
        Tool {
            name: "open_project",
            title: "Open project",
            description: "Opens a project (its folder or .ewproj file); closes the open one.",
            schema: object(json!({"path": {"type": "string"}}), &["path"]),
            read_only: false,
        },
        Tool {
            name: "create_project",
            title: "Create project",
            description: "Creates a project in a new folder and opens it. Templates: empty, board-2l (default), board-4l, arduino-shield.",
            schema: object(
                json!({
                    "path": {"type": "string", "description": "New folder"},
                    "name": {"type": "string"},
                    "template": {"type": "string", "enum": ["empty", "board-2l", "board-4l", "arduino-shield", "demo"]},
                    "width": {"type": "number", "description": "Board width in mm"},
                    "height": {"type": "number", "description": "Board height in mm"},
                }),
                &["path", "name"],
            ),
            read_only: false,
        },
        Tool {
            name: "project_info",
            title: "Project info",
            description: "The open project: name, documents, units, unsaved changes.",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "save_project",
            title: "Save project",
            description: "Writes the changes to disk.",
            schema: object(json!({}), &[]),
            read_only: false,
        },
        Tool {
            name: "list_parts",
            title: "List parts",
            description: "The parts of the schematic: designator, value, footprint, sheet and every pin with number, name and net.",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "list_nets",
            title: "List nets",
            description: "The nets with their pins (designator.pin).",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "list_symbols",
            title: "List project symbols",
            description: "The symbols of the project library (name, description, pins, default footprint).",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "search_library",
            title: "Search the base library",
            description: "Full-text search in the base library (KiCad symbols and footprints, if installed). Use the full name (library:name) in place_part or as a footprint. `category` (see list_part_categories) keeps the parts of a category, for example `ic/power` for regulators.",
            schema: object(
                json!({
                    "text": {"type": "string"},
                    "kind": {"type": "string", "enum": ["symbol", "footprint"]},
                    "category": {"type": "string", "description": "Part category such as passive/resistor or ic/mcu/ST"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 100},
                }),
                &["text"],
            ),
            read_only: true,
        },
        Tool {
            name: "list_part_categories",
            title: "Part categories",
            description: "The categories of the part catalog (passive parts, discrete semiconductors, ICs by function and microcontrollers by vendor, connectors, …) with their number of parts.",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "part_packages",
            title: "Packages of a part",
            description: "The packages a base library symbol can have: its own footprint, or for basic parts (resistors, capacitors, LEDs, pin headers …) the footprints that fit, the common ones first. Pass the chosen footprint to place_part.",
            schema: object(
                json!({"symbol": {"type": "string", "description": "library:name, for example Device:R"}}),
                &["symbol"],
            ),
            read_only: true,
        },
        Tool {
            name: "list_footprint_presets",
            title: "Footprint presets",
            description: "Footprint wizard presets usable as a footprint without any library: 0402 … 2512 chips, SOIC, TSSOP, QFP, QFN, BGA, pin headers.",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "place_part",
            title: "Place part",
            description: "Places a symbol on a sheet. A symbol missing in the project is taken from the base library. Without `at`, a free place is used. Returns the designator and the pins.",
            schema: object(
                json!({
                    "symbol": {"type": "string", "description": "R, C, LED, … or a base library name such as Device:R"},
                    "component": {"type": "string", "description": "A component of the project library instead of a symbol"},
                    "designator": {"type": "string"},
                    "value": {"type": "string"},
                    "footprint": {"type": "string", "description": "Footprint name or wizard preset (0805, SOIC-8, …)"},
                    "sheet": {"type": "string"},
                    "at": xy.clone(),
                    "rotation": {"type": "number", "description": "Degrees, counter-clockwise"},
                    "mirror": {"type": "boolean"},
                    "unit": {"type": "integer", "minimum": 1},
                }),
                &[],
            ),
            read_only: false,
        },
        Tool {
            name: "edit_part",
            title: "Edit part",
            description: "Changes the value, footprint, designator or properties (MPN, Manufacturer, …) of a part.",
            schema: object(
                json!({
                    "designator": {"type": "string"},
                    "value": {"type": "string"},
                    "footprint": {"type": "string"},
                    "rename": {"type": "string"},
                    "properties": {"type": "object", "additionalProperties": {"type": "string"}},
                }),
                &["designator"],
            ),
            read_only: false,
        },
        Tool {
            name: "connect_pins",
            title: "Connect pins",
            description: "Connects pins to a net: a short wire and a net label (global across sheets) or a power port. Pins are designator.pin with the pin number or name (R1.2, U1.VCC).",
            schema: object(
                json!({
                    "net": {"type": "string"},
                    "pins": {"type": "array", "items": {"type": "string"}, "minItems": 1},
                    "style": {"type": "string", "enum": ["auto", "label", "global", "power"]},
                }),
                &["net", "pins"],
            ),
            read_only: false,
        },
        Tool {
            name: "mark_no_connect",
            title: "Mark pins unconnected",
            description: "Puts no-connect flags on pins that stay open on purpose.",
            schema: object(
                json!({"pins": {"type": "array", "items": {"type": "string"}, "minItems": 1}}),
                &["pins"],
            ),
            read_only: false,
        },
        Tool {
            name: "run_erc",
            title: "Electrical rules check",
            description: "Checks the schematic: unconnected pins, conflicting outputs, single-pin nets, … Returns the issues with severity.",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "update_board",
            title: "Update board from schematic",
            description: "Brings the board up to date with the schematic: new footprints (placed below the board), nets, values.",
            schema: object(json!({"board": board_property()}), &[]),
            read_only: false,
        },
        Tool {
            name: "board_info",
            title: "Board info",
            description: "The board outline (mm), copper layers, footprints with position, rotation and side, and the number of unrouted connections.",
            schema: object(json!({"board": board_property()}), &[]),
            read_only: true,
        },
        Tool {
            name: "place_footprint",
            title: "Place footprint",
            description: "Puts a footprint at a position (mm), with a rotation (degrees) and side.",
            schema: object(
                json!({
                    "designator": {"type": "string"},
                    "at": xy,
                    "rotation": {"type": "number"},
                    "side": {"type": "string", "enum": ["top", "bottom"]},
                    "board": board_property(),
                }),
                &["designator", "at"],
            ),
            read_only: false,
        },
        Tool {
            name: "arrange_footprints",
            title: "Arrange footprints",
            description: "Puts footprints in rows inside the board outline (default: all that are not on the board yet).",
            schema: object(
                json!({
                    "designators": {"type": "array", "items": {"type": "string"}},
                    "gap": {"type": "number", "description": "mm"},
                    "board": board_property(),
                }),
                &[],
            ),
            read_only: false,
        },
        Tool {
            name: "route_board",
            title: "Route board",
            description: "Routes the unrouted connections with the built-in autorouter: 45° bends, vias between the copper layers, rip-up and reroute; sizes and clearances from the design rules. Reports what could not be routed.",
            schema: object(
                json!({
                    "nets": {"type": "array", "items": {"type": "string"}},
                    "layers": {"type": "array", "items": {"type": "string", "enum": ["top", "bottom", "in1", "in2", "in3", "in4"]}},
                    "width": {"type": "number", "description": "Track width in mm"},
                    "vias": {"type": "boolean", "description": "Vias between the layers (default true)"},
                    "ripup": {"type": "boolean", "description": "Route the nets from scratch: take their unlocked tracks and vias out first"},
                    "board": board_property(),
                }),
                &[],
            ),
            read_only: false,
        },
        Tool {
            name: "fill_zones",
            title: "Fill zones",
            description: "Fills the copper zones of the board.",
            schema: object(json!({"board": board_property()}), &[]),
            read_only: false,
        },
        Tool {
            name: "run_drc",
            title: "Design rules check",
            description: "Checks the board: clearances, track widths, unrouted connections, … Returns the findings.",
            schema: object(json!({"board": board_property()}), &[]),
            read_only: true,
        },
        Tool {
            name: "generate_outputs",
            title: "Generate manufacturing files",
            description: "Runs the project's output job: Gerber, drill, BOM, pick and place, PDF. Returns the written files.",
            schema: object(
                json!({"job": {"type": "string", "description": "Job name (default: the first)"}}),
                &[],
            ),
            read_only: false,
        },
        Tool {
            name: "undo",
            title: "Undo",
            description: "Undoes the last change (every tool call is one step).",
            schema: object(json!({}), &[]),
            read_only: false,
        },
        Tool {
            name: "redo",
            title: "Redo",
            description: "Redoes the last undone change.",
            schema: object(json!({}), &[]),
            read_only: false,
        },
        Tool {
            name: "datasheet_info",
            title: "Datasheet info",
            description: "Opens a PDF datasheet: title, author, page sizes, bookmarks with pages, scanned pages.",
            schema: object(
                json!({"path": {"type": "string", "description": "Absolute path of the PDF file"}}),
                &["path"],
            ),
            read_only: true,
        },
        Tool {
            name: "datasheet_text",
            title: "Datasheet text",
            description: "The text of datasheet pages, line by line (tables keep their rows). Use from/to to read a few pages at a time.",
            schema: object(
                json!({
                    "path": {"type": "string"},
                    "from": {"type": "integer", "minimum": 1},
                    "to": {"type": "integer", "minimum": 1},
                }),
                &["path"],
            ),
            read_only: true,
        },
        Tool {
            name: "datasheet_extract",
            title: "Extract a part draft",
            description: "Recognises the part in a PDF datasheet: name, manufacturer, packages (family, pins, JEDEC dimensions A, A1, b, c, D, E, E1, e, L, D2, E2 in mm with min/nom/max) and pins (name, type, function, pad numbers per package name). Values without a source are standard package values. Check and correct the draft before generating.",
            schema: object(json!({"path": {"type": "string"}}), &["path"]),
            read_only: true,
        },
        Tool {
            name: "part_draft_read",
            title: "Read a part draft",
            description: "Reads a part draft file (*.part.json), for example the one the user saved in the app's part generator.",
            schema: object(json!({"path": {"type": "string"}}), &["path"]),
            read_only: true,
        },
        Tool {
            name: "part_draft_write",
            title: "Write a part draft",
            description: "Writes a part draft file (same shape as datasheet_extract returns). Without path: parts/<name>.part.json in the open project. The app loads it again in its part generator.",
            schema: object(
                json!({
                    "draft": {"type": "object"},
                    "path": {"type": "string"},
                }),
                &["draft"],
            ),
            read_only: false,
        },
        Tool {
            name: "part_preview",
            title: "Preview a part",
            description: "What part_generate would make for one package of a draft: symbol (units, pins), footprint (name, pads), component, warnings and library check findings. Nothing is stored.",
            schema: object(
                json!({
                    "draft": {"type": "object"},
                    "package": {"type": "string", "description": "A package name of the draft"},
                    "options": {"type": "object", "description": "density (least|nominal|most), name, footprint, splitAbove, unitSize"},
                }),
                &["draft", "package"],
            ),
            read_only: true,
        },
        Tool {
            name: "part_generate",
            title: "Generate a part",
            description: "Stores symbol, footprint (IPC-7351 lands), 3D model (models/<footprint>.step) and component for one package of a draft in a project library. Check part_preview and the duplicates it reports first.",
            schema: object(
                json!({
                    "draft": {"type": "object"},
                    "package": {"type": "string"},
                    "options": {"type": "object"},
                    "library": {"type": "string", "description": "Library name (default: the first project library)"},
                    "model": {"type": "boolean", "description": "Write the 3D model (default true)"},
                }),
                &["draft", "package"],
            ),
            read_only: false,
        },
        Tool {
            name: "list_mechanical",
            title: "Mechanical bodies",
            description: "The enclosure parts, panels, screws and carrier boards of a board's 3D assembly: name, kind, STEP file, position (mm, z from the board's bottom face) and rotation (degrees about x, y, z), whether shown and checked.",
            schema: object(json!({"board": board_property()}), &[]),
            read_only: true,
        },
        Tool {
            name: "add_mechanical",
            title: "Add a mechanical body",
            description: "Adds a STEP file (enclosure part, lid, panel, screw, carrier board) to the board's 3D assembly; it is copied into the project's mechanical/ folder. Default position: the board's centre.",
            schema: object(
                json!({
                    "file": {"type": "string", "description": "Absolute path of the STEP file"},
                    "name": {"type": "string"},
                    "kind": {"type": "string", "enum": ["enclosure", "lid", "panel", "screw", "carrier", "other"]},
                    "at": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Position [x, y, z] in mm"},
                    "rotate": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Rotation about x, y, z in degrees"},
                    "board": board_property(),
                }),
                &["file"],
            ),
            read_only: false,
        },
        Tool {
            name: "edit_mechanical",
            title: "Move or change a mechanical body",
            description: "Moves, turns, shows, hides or renames a mechanical body, makes it transparent (opacity 5–100) or leaves it out of the check; remove: true removes it.",
            schema: object(
                json!({
                    "body": {"type": "string", "description": "Name or id"},
                    "at": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Position [x, y, z] in mm"},
                    "rotate": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Rotation about x, y, z in degrees"},
                    "name": {"type": "string"},
                    "hidden": {"type": "boolean"},
                    "opacity": {"type": "integer", "minimum": 5, "maximum": 100},
                    "check": {"type": "boolean"},
                    "remove": {"type": "boolean"},
                    "board": board_property(),
                }),
                &["body"],
            ),
            read_only: false,
        },
        Tool {
            name: "check_enclosure",
            title: "Enclosure check",
            description: "Collisions (errors) and clearances below the minimum (warnings, default 0.5 mm from the design rules) of the board and every part against the mechanical bodies, with the place in mm. Parts without a 3D model count as boxes of their courtyard and height.",
            schema: object(
                json!({
                    "clearance": {"type": "number", "description": "Minimum clearance in mm"},
                    "board": board_property(),
                }),
                &[],
            ),
            read_only: true,
        },
        Tool {
            name: "board_from_enclosure",
            title: "Board outline and areas from the enclosure",
            description: "outline: replaces the board outline with the room inside the enclosure at the board plane, less the clearance (cut-outs stay). areas: adds keep-out areas where the enclosure crosses the board and height areas that limit the part height under the lid and above the floor.",
            schema: object(
                json!({
                    "what": {"type": "string", "enum": ["outline", "areas"]},
                    "clearance": {"type": "number", "description": "Gap to the enclosure in mm (outline; default the design rules' minimum)"},
                    "board": board_property(),
                }),
                &["what"],
            ),
            read_only: false,
        },
        Tool {
            name: "make_enclosure",
            title: "Make a box enclosure",
            description: "Makes a simple box enclosure that fits the board (bottom shell with bosses under the mounting holes, flat lid above the tallest part) and adds both parts as mechanical bodies.",
            schema: object(
                json!({
                    "margin": {"type": "number", "description": "Gap between the board edge and the walls in mm (default 0.5)"},
                    "board": board_property(),
                }),
                &[],
            ),
            read_only: false,
        },
        Tool {
            name: "system_info",
            title: "Systems of boards",
            description: "The systems of the project (several boards that belong together): their boards (of this or other projects) with their place in 3D, the connectors that mate directly and the cables with their wires.",
            schema: object(
                json!({"system": {"type": "string", "description": "System name (default: all)"}}),
                &[],
            ),
            read_only: true,
        },
        Tool {
            name: "system_check",
            title: "Connection check across boards",
            description: "Checks a system: mating pins with different signals (also swapped pairs), supplies meeting signals, signals meeting unconnected pins, pin counts, cable wires, and collisions between the boards in 3D. To fix a signal name use call_engine system.renameSignal; aliases with system.setAliases.",
            schema: object(
                json!({"system": {"type": "string", "description": "System name (default: the first)"}}),
                &[],
            ),
            read_only: true,
        },
        Tool {
            name: "list_engine_methods",
            title: "Engine methods",
            description: "Every method of the ElectronicWerk engine with a summary, for call_engine.",
            schema: object(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "call_engine",
            title: "Call an engine method",
            description: "Calls any engine method (see list_engine_methods and the engine API reference). Lengths there are nanometres and objects are addressed by id.",
            schema: object(
                json!({"method": {"type": "string"}, "params": {}}),
                &["method"],
            ),
            read_only: false,
        },
    ]
}

/// The MCP server state.
struct Server {
    engine: Engine,
    autosave: bool,
    version: &'static str,
}

impl Server {
    #[allow(clippy::needless_pass_by_value, reason = "called with json! literals")]
    fn engine_call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let request = json!({ "method": method, "params": params });
        let reply: Value = serde_json::from_str(&self.engine.dispatch(&request.to_string()))
            .map_err(|error| error.to_string())?;
        match reply.get("result") {
            Some(result) => Ok(result.clone()),
            None => Err(reply["error"]["message"]
                .as_str()
                .unwrap_or("unknown engine error")
                .to_owned()),
        }
    }

    fn board_doc(&mut self, args: &Map<String, Value>) -> Result<Value, String> {
        let info = self.engine_call("design.board", pick(args, &["board"]))?;
        Ok(info["id"].clone())
    }

    #[allow(clippy::too_many_lines, reason = "one arm per tool")]
    fn tool(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
        let all = Value::Object(args.clone());
        match name {
            "open_project" => {
                let _ = self.engine_call("project.close", json!({ "discard": false }));
                self.engine_call("project.open", pick(args, &["path"]))
            }
            "create_project" => {
                let _ = self.engine_call("project.close", json!({ "discard": false }));
                let mut params = pick(args, &["path", "name", "template"]);
                if let (Some(w), Some(h)) = (
                    args.get("width").and_then(Value::as_f64),
                    args.get("height").and_then(Value::as_f64),
                ) {
                    #[allow(clippy::cast_possible_truncation, reason = "millimetres to nanometres")]
                    let board = json!({
                        "width": (w * 1e6).round() as i64,
                        "height": (h * 1e6).round() as i64,
                        "layers": 2,
                        "thickness": 1_600_000,
                    });
                    params["board"] = board;
                }
                if params.get("template").is_none() {
                    params["template"] = json!("board-2l");
                }
                self.engine_call("project.create", params)
            }
            "project_info" => self.engine_call("project.info", Value::Null),
            "save_project" => self.engine_call("project.save", Value::Null),
            "list_parts" => self.engine_call("design.components", Value::Null),
            "list_nets" => self.engine_call("design.nets", Value::Null),
            "list_symbols" => self.engine_call("schematic.symbols", Value::Null),
            "list_footprint_presets" => self.engine_call("design.presets", Value::Null),
            "list_part_categories" => self.engine_call("library.categories", json!({})),
            "part_packages" => {
                let symbol = args
                    .get("symbol")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let (library, name) = symbol.split_once(':').unwrap_or(("", symbol));
                let mut query = json!({"text": name, "kind": "symbol", "limit": 50});
                if !library.is_empty() {
                    query["libraries"] = json!([library]);
                }
                let found = self.engine_call("library.search", query)?;
                let id = found["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|item| item["name"] == name)
                    .map(|item| item["id"].clone())
                    .ok_or_else(|| format!("the base library has no symbol {symbol}"))?;
                let packages = self.engine_call("library.packages", json!({"id": id}))?;
                let list: Vec<Value> = packages["packages"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| {
                        json!({
                            "footprint": format!("{}:{}", p["library"].as_str().unwrap_or(""), p["name"].as_str().unwrap_or("")),
                            "pads": p["pads"],
                            "mounting": p["mounting"],
                            "model": p["model"],
                            "common": p["recommended"],
                        })
                    })
                    .collect();
                Ok(json!({"fixed": packages["fixed"], "packages": list}))
            }
            "search_library" => {
                let mut params = json!({ "text": args.get("text").cloned().unwrap_or_default() });
                if let Some(kind) = args.get("kind") {
                    params["kind"] = kind.clone();
                }
                if let Some(category) = args.get("category") {
                    params["category"] = category.clone();
                    params["kind"] = json!("symbol");
                }
                params["limit"] = args.get("limit").cloned().unwrap_or(json!(20));
                let result = self.engine_call("library.search", params)?;
                let items: Vec<Value> = result["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|item| {
                        json!({
                            "name": format!(
                                "{}:{}",
                                item["library"].as_str().unwrap_or(""),
                                item["name"].as_str().unwrap_or("")
                            ),
                            "kind": item["kind"],
                            "description": item["description"],
                            "pins": item["pins"],
                        })
                    })
                    .collect();
                Ok(json!({ "total": result["total"], "items": items }))
            }
            "place_part" => self.engine_call("design.place", all),
            "edit_part" => self.engine_call("design.set", all),
            "connect_pins" => self.engine_call("design.connect", all),
            "mark_no_connect" => self.engine_call("design.noConnect", all),
            "run_erc" => self.engine_call("schematic.erc", Value::Null),
            "update_board" => self.engine_call("design.updateBoard", all),
            "board_info" => self.engine_call("design.board", all),
            "place_footprint" => self.engine_call("design.placeFootprint", all),
            "arrange_footprints" => self.engine_call("design.arrange", all),
            "route_board" => {
                // Layer names as the tool offers them (`top`, `in1`, …).
                let mut params = all;
                if let Some(layers) = params.get_mut("layers").and_then(Value::as_array_mut) {
                    for layer in layers {
                        if let Some(name) = layer.as_str()
                            && !name.starts_with("cu.")
                        {
                            *layer = json!(format!("cu.{name}"));
                        }
                    }
                }
                self.engine_call("design.route", params)
            }
            "fill_zones" => {
                let doc = self.board_doc(args)?;
                self.engine_call("pcb.fillZones", json!({ "doc": doc }))
            }
            "run_drc" => {
                let doc = self.board_doc(args)?;
                let report = self.engine_call("pcb.drc", json!({ "doc": doc }))?;
                let findings: Vec<Value> = report["findings"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|f| f["excluded"] != true)
                    .map(|f| json!({"severity": f["severity"], "code": f["code"], "message": f["message"]}))
                    .collect();
                Ok(json!({
                    "errors": findings.iter().filter(|f| f["severity"] == "error").count(),
                    "warnings": findings.iter().filter(|f| f["severity"] == "warning").count(),
                    "unrouted": report["airwires"].as_array().map_or(0, Vec::len),
                    "findings": findings,
                }))
            }
            "generate_outputs" => {
                let info = self.engine_call("project.info", Value::Null)?;
                let wanted = args.get("job").and_then(Value::as_str);
                let job = info["documents"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|doc| doc["kind"] == "outputJob")
                    .find(|doc| wanted.is_none_or(|name| doc["name"] == name))
                    .map(|doc| doc["id"].clone())
                    .ok_or_else(|| "the project has no such output job".to_owned())?;
                self.engine_call("outputs.run", json!({ "job": job }))
            }
            "datasheet_info" => self.engine_call("datasheet.read", pick(args, &["path"])),
            "datasheet_text" => {
                self.engine_call("datasheet.text", pick(args, &["path", "from", "to"]))
            }
            "datasheet_extract" => self.engine_call("datasheet.extract", pick(args, &["path"])),
            "part_draft_read" => self.engine_call("part.draftLoad", pick(args, &["path"])),
            "part_draft_write" => {
                self.engine_call("part.draftSave", pick(args, &["draft", "path"]))
            }
            "part_preview" => {
                let preview =
                    self.engine_call("part.preview", pick(args, &["draft", "package", "options"]))?;
                let duplicates = self
                    .engine_call(
                        "part.duplicates",
                        pick(args, &["draft", "package", "options"]),
                    )
                    .unwrap_or(Value::Null);
                let pins: Vec<Value> = preview["symbol"]["units"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|unit| unit["pins"].as_array().cloned().unwrap_or_default())
                    .map(|pin| json!({"number": pin["number"], "name": pin["name"], "kind": pin["kind"]}))
                    .collect();
                let pads: Vec<Value> = preview["footprint"]["pads"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|pad| json!({"number": pad["number"], "at": pad["at"], "size": pad["size"]}))
                    .collect();
                Ok(json!({
                    "symbol": {"name": preview["symbol"]["name"], "units": preview["symbol"]["units"].as_array().map_or(0, Vec::len), "pins": pins},
                    "footprint": {"name": preview["footprint"]["name"], "description": preview["footprint"]["description"], "pads": pads},
                    "component": preview["component"],
                    "warnings": preview["warnings"],
                    "findings": preview["findings"],
                    "duplicates": duplicates,
                }))
            }
            "part_generate" => {
                let mut params = pick(args, &["draft", "package", "options", "model"]);
                if let Some(name) = args.get("library").and_then(Value::as_str) {
                    let info = self.engine_call("project.info", Value::Null)?;
                    let doc = info["documents"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|d| d["kind"] == "library" && d["name"] == name)
                        .map(|d| d["id"].clone())
                        .ok_or_else(|| format!("the project has no library {name}"))?;
                    params["doc"] = doc;
                }
                self.engine_call("part.generate", params)
            }
            "list_mechanical" => {
                let doc = self.board_doc(args)?;
                let list = self.engine_call("mechanical.list", json!({ "doc": doc }))?;
                let bodies: Vec<Value> = list["bodies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|b| {
                        json!({
                            "id": b["id"], "name": b["name"], "kind": b["kind"], "path": b["path"],
                            "at": nm_to_mm3(&b["position"]), "rotate": b["rotation"],
                            "hidden": b["hidden"], "opacity": b["opacity"], "check": b["check"],
                            "fileExists": b["exists"],
                        })
                    })
                    .collect();
                Ok(json!({ "bodies": bodies, "clearance": list["clearance"] }))
            }
            "add_mechanical" => {
                let doc = self.board_doc(args)?;
                let mut params = pick(args, &["file", "name", "kind"]);
                params["doc"] = doc;
                if let Some(at) = args.get("at") {
                    params["position"] = mm_to_nm3(at)?;
                }
                if let Some(rotate) = args.get("rotate") {
                    params["rotation"] = rotate.clone();
                }
                self.engine_call("mechanical.add", params)
            }
            "edit_mechanical" => {
                let doc = self.board_doc(args)?;
                let wanted = args
                    .get("body")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "body is missing".to_owned())?;
                let list = self.engine_call("mechanical.list", json!({ "doc": doc }))?;
                let id = list["bodies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|b| b["name"] == wanted || b["id"] == wanted)
                    .map(|b| b["id"].clone())
                    .ok_or_else(|| format!("the board has no body {wanted}"))?;
                if args.get("remove").and_then(Value::as_bool) == Some(true) {
                    return self
                        .engine_call("mechanical.remove", json!({ "doc": doc, "ids": [id] }));
                }
                let mut params = pick(args, &["name", "hidden", "opacity", "check"]);
                params["doc"] = doc;
                params["id"] = id;
                if let Some(at) = args.get("at") {
                    params["position"] = mm_to_nm3(at)?;
                }
                if let Some(rotate) = args.get("rotate") {
                    params["rotation"] = rotate.clone();
                }
                self.engine_call("mechanical.update", params)
            }
            "check_enclosure" => {
                let doc = self.board_doc(args)?;
                let mut params = pick(args, &["clearance"]);
                params["doc"] = doc;
                let report = self.engine_call("mechanical.check", params)?;
                let findings: Vec<Value> = report["findings"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| {
                        json!({
                            "severity": f["severity"], "code": f["code"], "message": f["message"],
                            "at": f["point"], "accepted": f["excluded"],
                        })
                    })
                    .collect();
                Ok(json!({
                    "errors": report["errors"],
                    "warnings": report["warnings"],
                    "findings": findings,
                    "partsAsBoxes": report["standIns"],
                    "needTessellation": report["tessellate"],
                }))
            }
            "board_from_enclosure" => {
                let doc = self.board_doc(args)?;
                match args.get("what").and_then(Value::as_str) {
                    Some("outline") => {
                        let mut params = pick(args, &["clearance"]);
                        params["doc"] = doc;
                        self.engine_call("mechanical.outline", params)
                    }
                    Some("areas") => self.engine_call("mechanical.areas", json!({ "doc": doc })),
                    _ => Err("what must be outline or areas".to_owned()),
                }
            }
            "system_info" | "system_check" => {
                let info = self.engine_call("project.info", Value::Null)?;
                let wanted = args.get("system").and_then(Value::as_str);
                let systems: Vec<Value> = info["documents"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|d| d["kind"] == "system" && wanted.is_none_or(|w| d["name"] == w))
                    .map(|d| d["id"].clone())
                    .collect();
                if name == "system_check" {
                    let doc = systems
                        .first()
                        .ok_or_else(|| "the project has no such system".to_owned())?;
                    let checked = self.engine_call("system.check", json!({ "doc": doc }))?;
                    let findings: Vec<Value> = checked["findings"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|f| json!({"severity": f["severity"], "code": f["code"], "message": f["message"], "accepted": f["excluded"]}))
                        .collect();
                    return Ok(
                        json!({"errors": checked["errors"], "warnings": checked["warnings"], "findings": findings}),
                    );
                }
                let mut out = Vec::new();
                for doc in systems {
                    out.push(self.engine_call("system.info", json!({ "doc": doc }))?);
                }
                Ok(json!({ "systems": out }))
            }
            "make_enclosure" => {
                let doc = self.board_doc(args)?;
                let mut params = pick(args, &["margin"]);
                params["doc"] = doc;
                self.engine_call("mechanical.enclosure", params)
            }
            "undo" => self.engine_call("edit.undo", Value::Null),
            "redo" => self.engine_call("edit.redo", Value::Null),
            "list_engine_methods" => Ok(ew_core::docs::methods()),
            "call_engine" => {
                let method = args
                    .get("method")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "method is missing".to_owned())?
                    .to_owned();
                let params = args.get("params").cloned().unwrap_or(Value::Null);
                self.engine_call(&method, params)
            }
            other => Err(format!("unknown tool {other}")),
        }
    }

    /// Saves after a change (autosave).
    fn autosave(&mut self) {
        if !self.autosave {
            return;
        }
        if let Ok(info) = self.engine_call("project.info", Value::Null)
            && info["history"]["dirty"] == true
        {
            let _ = self.engine_call("project.save", Value::Null);
        }
    }

    fn call_tool(&mut self, params: &Value) -> Value {
        let name = params["name"].as_str().unwrap_or_default().to_owned();
        let args = params["arguments"].as_object().cloned().unwrap_or_default();
        let read_only = tools()
            .iter()
            .find(|tool| tool.name == name)
            .is_some_and(|tool| tool.read_only);
        let outcome = self.tool(&name, &args);
        if !read_only && outcome.is_ok() {
            self.autosave();
        }
        match outcome {
            Ok(value) => {
                let structured = if value.is_object() {
                    value.clone()
                } else {
                    json!({ "result": value })
                };
                let mut result = json!({
                    "content": [{"type": "text", "text": value.to_string()}],
                    "isError": false,
                });
                if self.version != "2024-11-05" && self.version != "2025-03-26" {
                    result["structuredContent"] = structured;
                }
                result
            }
            Err(message) => json!({
                "content": [{"type": "text", "text": message}],
                "isError": true,
            }),
        }
    }

    fn list_tools() -> Value {
        let list: Vec<Value> = tools()
            .into_iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "title": tool.title,
                    "description": tool.description,
                    "inputSchema": tool.schema,
                    "annotations": {
                        "title": tool.title,
                        "readOnlyHint": tool.read_only,
                        "destructiveHint": false,
                        "openWorldHint": false,
                    },
                })
            })
            .collect();
        json!({ "tools": list })
    }

    /// Handles one request; `None` for notifications.
    fn handle(&mut self, message: &Value) -> Option<Value> {
        let id = message.get("id").cloned();
        let method = message["method"].as_str().unwrap_or_default();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => {
                let requested = params["protocolVersion"].as_str().unwrap_or_default();
                self.version = VERSIONS
                    .iter()
                    .find(|v| **v == requested)
                    .copied()
                    .unwrap_or(VERSIONS[0]);
                Ok(json!({
                    "protocolVersion": self.version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {
                        "name": "electronicwerk",
                        "title": "ElectronicWerk",
                        "version": ew_core::VERSION,
                    },
                    "instructions": INSTRUCTIONS,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(Self::list_tools()),
            "tools/call" => Ok(self.call_tool(&params)),
            _ if method.starts_with("notifications/") => return None,
            other => Err((-32601, format!("method not found: {other}"))),
        };
        let id = id?;
        Some(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
            }
        })
    }
}

/// Picks some arguments.
/// `[x, y, z]` in nm as mm.
#[allow(clippy::cast_precision_loss, reason = "board coordinates")]
fn nm_to_mm3(v: &Value) -> Value {
    json!([
        v[0].as_i64().unwrap_or(0) as f64 / 1e6,
        v[1].as_i64().unwrap_or(0) as f64 / 1e6,
        v[2].as_i64().unwrap_or(0) as f64 / 1e6
    ])
}

/// `[x, y, z]` in mm as nm.
fn mm_to_nm3(v: &Value) -> Result<Value, String> {
    let values: Vec<f64> = v
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    if values.len() != 3 {
        return Err("expected [x, y, z] in mm".to_owned());
    }
    #[allow(clippy::cast_possible_truncation, reason = "millimetres to nanometres")]
    Ok(json!(
        values
            .iter()
            .map(|v| (v * 1e6).round() as i64)
            .collect::<Vec<_>>()
    ))
}

fn pick(args: &Map<String, Value>, keys: &[&str]) -> Value {
    let mut out = Map::new();
    for key in keys {
        if let Some(value) = args.get(*key) {
            out.insert((*key).to_owned(), value.clone());
        }
    }
    Value::Object(out)
}

/// Serves MCP until standard input ends.
pub fn serve(input: impl BufRead, out: &mut impl Write, args: &McpArgs) -> Outcome {
    let mut server = Server {
        engine: Engine::without_journal(),
        autosave: !args.no_autosave,
        version: VERSIONS[0],
    };
    if let Some(project) = &args.project
        && let Err(message) = server.engine_call("project.open", json!({ "path": project }))
    {
        let _ = writeln!(
            io::stderr(),
            "ewerk mcp: cannot open {}: {message}",
            project.display()
        );
    }
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| server.handle(m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(message) => server.handle(&message),
            Err(error) => Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": {"code": -32700, "message": format!("parse error: {error}")},
            })),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::{McpArgs, serve, tools};
    use serde_json::{Value, json};

    fn session(messages: &[Value]) -> Vec<Value> {
        let input: String = messages.iter().map(|m| m.to_string() + "\n").collect();
        let mut out = Vec::new();
        let _ = serve(
            input.as_bytes(),
            &mut out,
            &McpArgs {
                project: None,
                no_autosave: false,
            },
        )
        .unwrap();
        String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn negotiates_and_lists_tools() {
        let replies = session(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "resources/list"}),
            json!({"jsonrpc": "2.0", "id": 5, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}}),
        ]);
        assert_eq!(replies.len(), 5, "the notification has no reply");
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(replies[0]["result"]["serverInfo"]["name"], "electronicwerk");
        let listed = replies[1]["result"]["tools"].as_array().unwrap();
        assert_eq!(listed.len(), tools().len());
        assert!(listed.iter().all(|t| t["inputSchema"]["type"] == "object"));
        assert_eq!(replies[2]["result"], json!({}));
        assert_eq!(replies[3]["error"]["code"], -32601);
        assert_eq!(replies[4]["result"]["protocolVersion"], "2025-11-25");
    }

    #[test]
    fn reports_tool_errors_in_the_result() {
        let replies = session(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "list_parts", "arguments": {}}}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "list_engine_methods", "arguments": {}}}),
        ]);
        assert_eq!(replies[1]["result"]["isError"], true);
        assert!(
            replies[1]["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("project")
        );
        assert_eq!(replies[2]["result"]["isError"], false);
        let methods = &replies[2]["result"]["structuredContent"]["methods"];
        assert!(
            methods
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["name"] == "design.route")
        );
    }

    #[test]
    fn makes_a_part_from_a_datasheet() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("ew7021.pdf");
        std::fs::write(&pdf, ew_synth::datasheet::ew7021()).unwrap();
        let project = dir.path().join("Agent");
        let call = |id: u32, name: &str, arguments: Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
        // The draft as the recognition gives it, written and read back.
        let first = session(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}),
            call(
                2,
                "datasheet_text",
                json!({"path": pdf, "from": 2, "to": 2}),
            ),
            call(3, "datasheet_extract", json!({"path": pdf})),
        ]);
        assert!(
            first[1]["result"]["structuredContent"]["pages"][0]["text"]
                .as_str()
                .unwrap()
                .contains("Pin Functions")
        );
        let mut draft = first[2]["result"]["structuredContent"].clone();
        assert_eq!(draft["name"], "EW7021");
        // The agent corrects a pin name.
        for pin in draft["pins"].as_array_mut().unwrap() {
            if pin["name"] == "VCC" {
                pin["name"] = json!("VDD");
            }
        }
        let file = dir.path().join("ew7021.part.json");
        let replies = session(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}),
            call(2, "part_draft_write", json!({"draft": draft, "path": file})),
            call(3, "part_draft_read", json!({"path": file})),
            call(
                4,
                "create_project",
                json!({"path": project, "name": "Agent", "template": "empty"}),
            ),
            call(
                5,
                "part_preview",
                json!({"draft": draft, "package": "SOIC-8"}),
            ),
            call(
                6,
                "part_generate",
                json!({"draft": draft, "package": "SOIC-8", "model": false}),
            ),
        ]);
        for reply in &replies[1..] {
            assert_eq!(reply["result"]["isError"], false, "{reply}");
        }
        assert_eq!(
            replies[2]["result"]["structuredContent"]["pins"],
            draft["pins"]
        );
        let preview = &replies[4]["result"]["structuredContent"];
        assert_eq!(preview["footprint"]["name"], "SOIC-8_3.9x4.9mm_P1.27mm");
        assert!(
            preview["symbol"]["pins"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["name"] == "VDD")
        );
        assert_eq!(
            replies[5]["result"]["structuredContent"]["component"],
            "EW7021_SOIC-8"
        );
    }

    #[test]
    fn checks_an_enclosure() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Box");
        let call = |id: u32, name: &str, arguments: Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
        let replies = session(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}),
            call(
                2,
                "create_project",
                json!({"path": project, "name": "Box", "template": "demo"}),
            ),
            call(3, "make_enclosure", json!({})),
            call(4, "check_enclosure", json!({})),
            call(
                5,
                "edit_mechanical",
                json!({"body": "Enclosure lid", "at": [40, 30, -10]}),
            ),
            call(6, "check_enclosure", json!({})),
            call(7, "list_mechanical", json!({})),
            call(
                8,
                "edit_mechanical",
                json!({"body": "Enclosure lid", "remove": true}),
            ),
        ]);
        for reply in &replies[1..] {
            assert_eq!(reply["result"]["isError"], false, "{reply}");
        }
        assert_eq!(replies[3]["result"]["structuredContent"]["errors"], 0);
        let after = &replies[5]["result"]["structuredContent"];
        assert!(after["errors"].as_u64().unwrap() > 0, "{after}");
        assert_eq!(after["findings"][0]["code"], "mechanical-collision");
        let bodies = &replies[6]["result"]["structuredContent"]["bodies"];
        assert_eq!(bodies[1]["at"], json!([40.0, 30.0, -10.0]));
        assert!(project.join("mechanical/enclosure-lid.step").is_file());
    }

    #[test]
    fn checks_a_system() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Station");
        ew_format::store::create_project(&project, &ew_synth::system::generate(1)).unwrap();
        let call = |id: u32, name: &str, arguments: Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
        let replies = session(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}),
            call(2, "open_project", json!({"path": project})),
            call(3, "system_info", json!({})),
            call(4, "system_check", json!({"system": "Station"})),
        ]);
        for reply in &replies[1..] {
            assert_eq!(reply["result"]["isError"], false, "{reply}");
        }
        let systems = &replies[2]["result"]["structuredContent"]["systems"];
        assert_eq!(systems[0]["boards"].as_array().unwrap().len(), 3);
        let checked = &replies[3]["result"]["structuredContent"];
        assert_eq!(checked["errors"], 2, "{checked}");
        assert!(
            checked["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["message"].as_str().unwrap().contains("swapped"))
        );
    }
}
