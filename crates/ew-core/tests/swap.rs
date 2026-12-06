//! Pin and gate swapping through the engine API: the board pads change
//! nets, the schematic follows in the same undo step, so the board update
//! afterwards finds nothing to change.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation,
    reason = "test helpers may panic, take owned JSON and round millimetres to nm"
)]

use std::path::{Path, PathBuf};

use ew_core::Engine;
use serde_json::{Value, json};

fn call(engine: &mut Engine, method: &str, params: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &engine.dispatch(&json!({"method": method, "params": params}).to_string()),
    )
    .unwrap();
    assert!(reply.get("error").is_none(), "{method}: {reply}");
    reply["result"].clone()
}

fn error(engine: &mut Engine, method: &str, params: Value) -> String {
    let reply: Value = serde_json::from_str(
        &engine.dispatch(&json!({"method": method, "params": params}).to_string()),
    )
    .unwrap();
    reply["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn pad_nets(engine: &mut Engine, board: &Value, designator: &str) -> Vec<(String, Value)> {
    let doc = call(engine, "document.get", json!({"doc": board}));
    let nets: std::collections::HashMap<String, String> = doc["nets"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|n| {
                    (
                        n["id"].as_str().unwrap().to_owned(),
                        n["name"].as_str().unwrap().to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let fp = doc["footprints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["designator"] == designator)
        .unwrap()
        .clone();
    fp["pads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pad| {
            // The net by its id: a swap may rename a net, never replace it.
            let net = pad["net"].clone();
            let _ = &nets;
            (pad["number"].as_str().unwrap().to_owned(), net)
        })
        .collect()
}

fn open_units_fixture(dir: &Path) -> (Engine, Value) {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ew-kicad/tests/fixtures/units/units.kicad_pro");
    let mut imported = ew_kicad::import_project(&fixture, None).unwrap();
    ew_core::import::link_footprints(&mut imported.project);
    let created = ew_format::store::create_project(&dir.join("Units"), &imported.project).unwrap();
    let mut engine = Engine::without_journal();
    let snapshot = call(
        &mut engine,
        "project.open",
        json!({"path": created.root.join(&created.manifest_file)}),
    );
    let board = snapshot["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .clone();
    (engine, board)
}

#[test]
fn equal_units_swap_on_the_schematic_and_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, board) = open_units_fixture(dir.path());
    let gates = call(&mut engine, "design.gates", json!({"designator": "J1"}));
    assert_eq!(gates["swappable"][0]["units"], json!([1, 2]));
    let before = pad_nets(&mut engine, &board, "J1");
    let swapped = call(
        &mut engine,
        "design.swapGates",
        json!({"designator": "J1", "units": [1, 2]}),
    );
    assert_eq!(swapped["history"]["undoLabel"], "swap-gates");
    let after = pad_nets(&mut engine, &board, "J1");
    let net = |list: &[(String, Value)], pad: &str| {
        list.iter().find(|(n, _)| n == pad).unwrap().1.clone()
    };
    assert_eq!(net(&after, "1"), net(&before, "3"));
    assert_eq!(net(&after, "3"), net(&before, "1"));
    assert_eq!(net(&after, "2"), net(&before, "4"));
    // The schematic agrees with the board: the update changes nothing.
    let update = call(&mut engine, "design.updateBoard", Value::Null);
    assert_eq!(update["changes"], json!([]), "{update}");
    // A part with one unit has nothing to swap.
    assert!(
        error(
            &mut engine,
            "design.swapGates",
            json!({"designator": "J1", "units": [1, 1]})
        )
        .contains("two different units")
    );
}

#[test]
fn pins_with_labels_swap_their_nets() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let created = call(
        &mut engine,
        "project.create",
        json!({"path": dir.path().join("Swap"), "name": "Swap", "template": "board-2l"}),
    );
    let documents = created["documents"].as_array().unwrap().clone();
    let sheet = documents.iter().find(|d| d["kind"] == "schematic").unwrap()["id"].clone();
    let board = documents.iter().find(|d| d["kind"] == "pcb").unwrap()["id"].clone();
    let placed = call(
        &mut engine,
        "design.place",
        json!({"symbol": "R", "at": [50.8, 101.6]}),
    );
    let pin_at = |number: &str| -> [f64; 2] {
        let pin = placed["pins"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["number"] == number)
            .unwrap();
        [
            pin["at"][0].as_f64().unwrap(),
            pin["at"][1].as_f64().unwrap(),
        ]
    };
    for (number, net) in [("1", "IN"), ("2", "OUT")] {
        let [x, y] = pin_at(number);
        call(
            &mut engine,
            "schematic.add",
            json!({
                "doc": sheet,
                "item": {"kind": "label", "text": net},
                "at": [(x * 1e6).round() as i64, (y * 1e6).round() as i64],
            }),
        );
    }
    call(&mut engine, "design.updateBoard", Value::Null);
    let before = pad_nets(&mut engine, &board, "R1");
    assert_ne!(before[0].1, before[1].1);
    let swapped = call(
        &mut engine,
        "design.swapPins",
        json!({"designator": "R1", "pins": ["1", "2"]}),
    );
    assert_eq!(swapped["history"]["undoLabel"], "swap-pins");
    let after = pad_nets(&mut engine, &board, "R1");
    assert_eq!(after[0].1, before[1].1);
    assert_eq!(after[1].1, before[0].1);
    let update = call(&mut engine, "design.updateBoard", Value::Null);
    assert_eq!(update["changes"], json!([]), "{update}");
    // One undo step takes both sides back.
    call(&mut engine, "edit.undo", Value::Null);
    assert_eq!(pad_nets(&mut engine, &board, "R1"), before);
}
